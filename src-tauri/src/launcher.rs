use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

type R<T> = Result<T, String>;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub target: String,
    #[serde(default)]
    pub aumid: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub score: i64,
}

static INDEX: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static INDEXING: AtomicBool = AtomicBool::new(false);
static USAGE: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

fn usage_path() -> PathBuf {
    crate::config::data_dir().join("launcher_usage.json")
}

fn usage() -> HashMap<String, u32> {
    let mut u = USAGE.lock();
    if u.is_none() {
        *u = Some(std::fs::read_to_string(usage_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default());
    }
    u.clone().unwrap_or_default()
}

fn bump(key: &str) {
    let mut u = USAGE.lock();
    let map = u.get_or_insert_with(HashMap::new);
    *map.entry(key.to_string()).or_insert(0) += 1;
    if map.len() > 500 {
        let mut v: Vec<(String, u32)> = map.iter().map(|(k, v)| (k.clone(), *v)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v.truncate(300);
        *map = v.into_iter().collect();
    }
    let _ = crate::config::write_atomic(&usage_path(), &serde_json::to_string(map).unwrap_or_default());
}

fn key(e: &Entry) -> String {
    format!("{}|{}", e.kind, e.target.to_lowercase())
}

pub fn fuzzy(query: &str, text: &str) -> Option<i64> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let tl = text.to_lowercase();
    let ql: String = query.trim().to_lowercase();
    if tl == ql {
        return Some(1000);
    }
    if tl.starts_with(&ql) {
        return Some(800 - t.len() as i64);
    }
    if let Some(p) = tl.find(&ql) {
        let word_start = p == 0 || !tl[..p].chars().last().map(|c| c.is_alphanumeric()).unwrap_or(false);
        return Some(if word_start { 650 } else { 500 } - p as i64 - t.len() as i64 / 4);
    }
    let initials: String = tl.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).filter_map(|w| w.chars().next()).collect();
    if initials.starts_with(&ql.replace(' ', "")) && ql.len() >= 2 {
        return Some(450);
    }
    let mut score = 0i64;
    let mut ti = 0usize;
    let mut last: Option<usize> = None;
    for qc in &q {
        let mut found = None;
        while ti < t.len() {
            if t[ti] == *qc {
                found = Some(ti);
                ti += 1;
                break;
            }
            ti += 1;
        }
        let pos = found?;
        let start = pos == 0 || !t[pos - 1].is_alphanumeric();
        score += if start { 12 } else { 4 };
        if let Some(l) = last {
            if pos == l + 1 {
                score += 8;
            } else {
                score -= (pos - l) as i64 / 2;
            }
        }
        last = Some(pos);
    }
    Some(100 + score - t.len() as i64 / 3)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok {
    Num(f64),
    Op(char),
    LP,
    RP,
}

fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let mut out = vec![];
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == '.' || c == ',' {
            let st = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.' || cs[i] == ',') {
                i += 1;
            }
            let n: String = cs[st..i].iter().collect::<String>().replace(',', ".");
            out.push(Tok::Num(n.parse().ok()?));
            continue;
        }
        match c {
            '+' | '-' | '*' | '/' | '^' | '%' => out.push(Tok::Op(c)),
            'x' | 'х' | '×' => out.push(Tok::Op('*')),
            '÷' | ':' => out.push(Tok::Op('/')),
            '(' => out.push(Tok::LP),
            ')' => out.push(Tok::RP),
            _ => return None,
        }
        i += 1;
    }
    Some(out)
}

struct P {
    t: Vec<Tok>,
    i: usize,
}

impl P {
    fn peek(&self) -> Option<Tok> {
        self.t.get(self.i).copied()
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        while let Some(Tok::Op(c @ ('+' | '-'))) = self.peek() {
            self.i += 1;
            let r = self.term()?;
            v = if c == '+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        while let Some(Tok::Op(c @ ('*' | '/' | '%'))) = self.peek() {
            self.i += 1;
            let r = self.power()?;
            v = match c {
                '*' => v * r,
                '/' => v / r,
                _ => v % r,
            };
        }
        Some(v)
    }
    fn power(&mut self) -> Option<f64> {
        let b = self.unary()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.i += 1;
            let e = self.power()?;
            return Some(b.powf(e));
        }
        Some(b)
    }
    fn unary(&mut self) -> Option<f64> {
        match self.peek()? {
            Tok::Op('-') => {
                self.i += 1;
                Some(-self.unary()?)
            }
            Tok::Op('+') => {
                self.i += 1;
                self.unary()
            }
            Tok::Num(n) => {
                self.i += 1;
                Some(n)
            }
            Tok::LP => {
                self.i += 1;
                let v = self.expr()?;
                if self.peek() == Some(Tok::RP) {
                    self.i += 1;
                }
                Some(v)
            }
            _ => None,
        }
    }
}

pub fn calc(s: &str) -> Option<f64> {
    let s = s.trim().trim_start_matches('=');
    let toks = tokenize(s)?;
    if toks.len() < 2 || !toks.iter().any(|t| matches!(t, Tok::Op(_))) {
        return None;
    }
    let mut p = P { t: toks, i: 0 };
    let v = p.expr()?;
    (p.i == p.t.len() && v.is_finite()).then_some(v)
}

pub fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e15 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.8}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

const SETTINGS: &[(&str, &str)] = &[
    ("Параметры Windows", "ms-settings:"),
    ("Экран и дисплей", "ms-settings:display"),
    ("Звук", "ms-settings:sound"),
    ("Bluetooth и устройства", "ms-settings:bluetooth"),
    ("Сеть и интернет", "ms-settings:network"),
    ("Wi‑Fi", "ms-settings:network-wifi"),
    ("VPN", "ms-settings:network-vpn"),
    ("Персонализация", "ms-settings:personalization"),
    ("Фон рабочего стола", "ms-settings:personalization-background"),
    ("Цвета и тёмная тема", "ms-settings:colors"),
    ("Панель задач", "ms-settings:taskbar"),
    ("Приложения", "ms-settings:appsfeatures"),
    ("Приложения по умолчанию", "ms-settings:defaultapps"),
    ("Автозагрузка", "ms-settings:startupapps"),
    ("Учётные записи", "ms-settings:yourinfo"),
    ("Дата и время", "ms-settings:dateandtime"),
    ("Язык и регион", "ms-settings:regionlanguage"),
    ("Электропитание и батарея", "ms-settings:powersleep"),
    ("Хранилище", "ms-settings:storagesense"),
    ("Уведомления", "ms-settings:notifications"),
    ("Не беспокоить и фокусировка", "ms-settings:quiethours"),
    ("Мышь", "ms-settings:mousetouchpad"),
    ("Клавиатура", "ms-settings:keyboard"),
    ("Центр обновления Windows", "ms-settings:windowsupdate"),
    ("Безопасность Windows", "windowsdefender:"),
    ("Конфиденциальность", "ms-settings:privacy"),
    ("Ночной свет", "ms-settings:nightlight"),
    ("Принтеры и сканеры", "ms-settings:printers"),
    ("Диспетчер задач", "taskmgr.exe"),
    ("Панель управления", "control.exe"),
    ("Диспетчер устройств", "devmgmt.msc"),
    ("Редактор реестра", "regedit.exe"),
];

fn start_menu_dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(d) = dirs::data_dir() {
        v.push(d.join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Ok(pd) = std::env::var("ProgramData") {
        v.push(PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(d) = dirs::desktop_dir() {
        v.push(d);
    }
    v
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Entry>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, depth + 1, out);
            continue;
        }
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
        if !["lnk", "url", "exe", "appref-ms"].contains(&ext.as_str()) {
            continue;
        }
        let title = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let low = title.to_lowercase();
        if low.contains("uninstall") || low.contains("удален") || low.contains("readme") || low.starts_with("license") {
            continue;
        }
        let sub = p.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        out.push(Entry { kind: "app".into(), title, subtitle: sub, target: p.display().to_string(), aumid: None, icon: None, score: 0 });
    }
}

#[cfg(windows)]
fn store_apps() -> Vec<Entry> {
    use std::os::windows::process::CommandExt;
    let Ok(out) = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | Select-Object Name,AppID | ConvertTo-Json -Compress"])
        .creation_flags(0x0800_0000)
        .output()
    else {
        return vec![];
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let v: Value = serde_json::from_str(text.trim()).unwrap_or(Value::Null);
    let arr = match v {
        Value::Array(a) => a,
        Value::Object(_) => vec![v],
        _ => vec![],
    };
    arr.into_iter()
        .filter_map(|o| {
            let name = o["Name"].as_str()?.to_string();
            let id = o["AppID"].as_str()?.to_string();
            if !id.contains('!') {
                return None;
            }
            Some(Entry { kind: "app".into(), title: name, subtitle: "Приложение".into(), target: format!("shell:AppsFolder\\{id}"), aumid: Some(id), icon: None, score: 0 })
        })
        .collect()
}

#[cfg(not(windows))]
fn store_apps() -> Vec<Entry> {
    vec![]
}

pub fn dedup(mut v: Vec<Entry>) -> Vec<Entry> {
    let mut seen = std::collections::HashSet::new();
    v.retain(|e| seen.insert(format!("{}|{}", e.kind, e.title.to_lowercase())));
    v
}

pub fn rebuild(app: &AppHandle) {
    if INDEXING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("launcher-index".into())
        .spawn(move || {
            let t0 = std::time::Instant::now();
            let mut v = vec![];
            for d in start_menu_dirs() {
                walk(&d, 0, &mut v);
            }
            *INDEX.lock() = dedup(v.clone());
            let mut apps = store_apps();
            apps.extend(v);
            let all = dedup(apps);
            let n = all.len();
            *INDEX.lock() = all;
            INDEXING.store(false, Ordering::SeqCst);
            tracing::info!("поиск: проиндексировано {n} программ за {} мс", t0.elapsed().as_millis());
            let _ = app.emit_to("launcher", "launcher://indexed", n);
        })
        .ok();
}

fn extras(app: &AppHandle) -> Vec<Entry> {
    let mut v: Vec<Entry> = SETTINGS
        .iter()
        .map(|(t, target)| Entry { kind: "setting".into(), title: t.to_string(), subtitle: "Windows".into(), target: target.to_string(), aumid: None, icon: Some("Settings".into()), score: 0 })
        .collect();
    for (id, label) in crate::actions::BUILTINS {
        v.push(Entry { kind: "action".into(), title: label.to_string(), subtitle: "ShellPlus".into(), target: id.to_string(), aumid: None, icon: Some("Sparkles".into()), score: 0 });
    }
    for p in crate::profiles::list() {
        v.push(Entry {
            kind: "profile".into(),
            title: format!("Профиль: {}", p["name"].as_str().unwrap_or("")),
            subtitle: "Включить набор настроек".into(),
            target: p["id"].as_str().unwrap_or("").to_string(),
            aumid: None,
            icon: Some(p["icon"].as_str().unwrap_or("Layers").to_string()),
            score: 0,
        });
    }
    {
        let (servers, snippets) = {
            let st = app.state::<crate::AppState>();
            let cfg = st.config.read();
            (cfg.get("servers", "list"), cfg.get("servers", "snippets"))
        };
        let first = servers.as_array().and_then(|a| a.first()).and_then(|s| s["id"].as_str()).unwrap_or("").to_string();
        for s in servers.as_array().cloned().unwrap_or_default() {
            let (Some(id), Some(name)) = (s["id"].as_str(), s["name"].as_str()) else { continue };
            v.push(Entry { kind: "server".into(), title: format!("SSH: {name}"), subtitle: format!("{}@{}", s["user"].as_str().unwrap_or(""), s["host"].as_str().unwrap_or("")), target: id.to_string(), aumid: None, icon: Some("Server".into()), score: 0 });
        }
        for sn in snippets.as_array().cloned().unwrap_or_default() {
            let (Some(name), Some(cmd)) = (sn["name"].as_str(), sn["command"].as_str()) else { continue };
            let server = sn["server"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| first.clone());
            if server.is_empty() {
                continue;
            }
            v.push(Entry { kind: "snippet".into(), title: name.to_string(), subtitle: format!("Команда на сервере: {cmd}"), target: format!("{server}\u{1f}{cmd}"), aumid: None, icon: Some("SquareTerminal".into()), score: 0 });
        }
    }
    let show_windows = app.state::<crate::AppState>().config.read().get("launcher", "show_windows").as_bool().unwrap_or(true);
    for w in crate::winutil::list_windows() {
        if !show_windows || w.title.is_empty() {
            continue;
        }
        v.push(Entry { kind: "window".into(), title: w.title.clone(), subtitle: format!("Открытое окно · {}", Path::new(&w.exe).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()), target: w.hwnd.to_string(), aumid: w.aumid.clone(), icon: Some(w.exe.clone()), score: 0 });
    }
    v
}

pub fn search(app: &AppHandle, query: &str, limit: usize) -> Vec<Entry> {
    let q = query.trim();
    let used = usage();
    let mut out: Vec<Entry> = vec![];
    if let Some(v) = calc(q) {
        let s = fmt_num(v);
        out.push(Entry { kind: "calc".into(), title: format!("= {s}"), subtitle: "Enter — скопировать результат".into(), target: s, aumid: None, icon: Some("Calculator".into()), score: 100_000 });
    }
    if let Some(cmd) = q.strip_prefix('>') {
        let cmd = cmd.trim();
        if !cmd.is_empty() {
            out.push(Entry { kind: "command".into(), title: format!("Выполнить: {cmd}"), subtitle: "В новом окне терминала".into(), target: cmd.to_string(), aumid: None, icon: Some("SquareTerminal".into()), score: 99_000 });
        }
        return out;
    }
    let looks_path = q.len() > 2 && (q.chars().nth(1) == Some(':') || q.starts_with("\\\\") || q.starts_with('~'));
    if looks_path {
        let p = if let Some(rest) = q.strip_prefix('~') { dirs::home_dir().map(|h| h.join(rest.trim_start_matches(['/', '\\']))).unwrap_or_default() } else { PathBuf::from(q) };
        if p.exists() {
            out.push(Entry { kind: "file".into(), title: p.display().to_string(), subtitle: if p.is_dir() { "Открыть папку".into() } else { "Открыть файл".into() }, target: p.display().to_string(), aumid: None, icon: Some(if p.is_dir() { "Folder".into() } else { "File".into() }), score: 98_000 });
        }
    }
    let looks_url = !q.contains(' ') && q.contains('.') && (q.starts_with("http") || q.split('.').next_back().map(|t| (2..=6).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphabetic())).unwrap_or(false));
    if looks_url && calc(q).is_none() {
        out.push(Entry { kind: "url".into(), title: format!("Открыть {q}"), subtitle: "Сайт".into(), target: q.to_string(), aumid: None, icon: Some("Globe".into()), score: 97_000 });
    }
    if let Some(cq) = q.strip_prefix("v ").or_else(|| q.strip_prefix("м ")) {
        let cq = cq.trim().to_lowercase();
        let clips = app.state::<crate::AppState>().ext.tools.clip.lock().clone();
        out.extend(
            clips
                .into_iter()
                .filter(|c| c.kind == "text" && (cq.is_empty() || c.text.to_lowercase().contains(&cq)))
                .take(limit)
                .map(|c| Entry { kind: "clip".into(), title: c.text.lines().next().unwrap_or("").chars().take(120).collect(), subtitle: "Из истории буфера: Enter вставит".into(), target: c.id, aumid: None, icon: Some("Clipboard".into()), score: 0 }),
        );
        return out;
    }
    let mut pool = INDEX.lock().clone();
    pool.extend(extras(app));
    let mut scored: Vec<Entry> = pool
        .into_iter()
        .filter_map(|mut e| {
            let boost = *used.get(&key(&e)).unwrap_or(&0) as i64;
            if q.is_empty() {
                if boost == 0 || e.kind == "window" {
                    return None;
                }
                e.score = boost * 10;
                return Some(e);
            }
            let s = fuzzy(q, &e.title).or_else(|| fuzzy(q, &e.subtitle).map(|s| s / 3).filter(|s| *s > 120))?;
            let kind_bonus = match e.kind.as_str() {
                "app" => 40,
                "window" => 20,
                "profile" => 15,
                "setting" => 10,
                "server" | "snippet" => 12,
                _ => 0,
            };
            e.score = s + kind_bonus + (boost.min(50) * 6);
            Some(e)
        })
        .collect();
    scored.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
    out.extend(scored.into_iter().take(limit));
    if !q.is_empty() && out.iter().all(|e| e.kind != "url") {
        let engine = app.state::<crate::AppState>().config.read().get_str("launcher", "search_url");
        let engine = if engine.is_empty() { "https://www.google.com/search?q=".to_string() } else { engine };
        out.push(Entry { kind: "web".into(), title: format!("Искать в интернете: {q}"), subtitle: "Поисковик из настроек".into(), target: format!("{engine}{}", urlencode(q)), aumid: None, icon: Some("Search".into()), score: -1 });
    }
    out
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub async fn run(app: &AppHandle, e: Entry) -> R<()> {
    bump(&key(&e));
    let imp = crate::system::imp::shell_execute;
    match e.kind.as_str() {
        "app" | "file" => {
            if e.target.starts_with("shell:AppsFolder") {
                imp("explorer.exe", &e.target, "open", "", true)
            } else if Path::new(&e.target).is_dir() && app.state::<crate::AppState>().config.read().get_bool("general", "own_explorer") {
                crate::windows_mgr::open_tool(app, "explorer", &e.target).map_err(|x| x.to_string())
            } else {
                imp(&e.target, "", "open", "", true)
            }
        }
        "setting" => imp(&e.target, "", "open", "", true),
        "url" => crate::actions::run(app, crate::actions::Action::Url { url: e.target }).await.map(|_| ()),
        "web" => {
            if !(e.target.starts_with("https://") || e.target.starts_with("http://")) {
                return Err("Адрес поисковика должен начинаться с https://".into());
            }
            imp(&e.target, "", "open", "", true)
        }
        "action" => crate::actions::run(app, crate::actions::Action::Builtin { name: e.target, arg: None }).await.map(|_| ()),
        "profile" => crate::profiles::apply(app, &e.target).map(|_| ()),
        "window" => {
            crate::winutil::activate(e.target.parse().unwrap_or(0));
            Ok(())
        }
        "calc" => {
            let mut cb = arboard::Clipboard::new().map_err(|x| x.to_string())?;
            cb.set_text(e.target.clone()).map_err(|x| x.to_string())?;
            let _ = app.emit("island://notify", json!({"kind": "clipboard", "title": "Скопировано", "body": e.target}));
            Ok(())
        }
        "command" => imp("cmd.exe", &format!("/k {}", e.target), "open", "", true),
        "server" => crate::windows_mgr::open_tool(app, "terminal", &e.target).map_err(|x| x.to_string()),
        "snippet" => {
            let (server, command) = e.target.split_once('\u{1f}').ok_or("Неверная команда")?;
            crate::actions::run(app, crate::actions::Action::ServerCommand { server: server.to_string(), command: command.to_string(), show_output: true }).await.map(|_| ())
        }
        "clip" => crate::tools::clip_use(app.clone(), e.target, true).await,
        _ => Err("Неизвестный тип".into()),
    }
}

#[tauri::command]
pub async fn launcher_search(app: AppHandle, query: String) -> Vec<Entry> {
    if INDEX.lock().is_empty() {
        rebuild(&app);
    }
    let limit = app.state::<crate::AppState>().config.read().get("launcher", "max_results").as_u64().unwrap_or(40) as usize;
    tauri::async_runtime::spawn_blocking(move || search(&app, &query, limit.clamp(5, 100))).await.unwrap_or_default()
}

#[tauri::command]
pub async fn launcher_run(app: AppHandle, entry: Entry) -> R<()> {
    crate::windows_mgr::hide_launcher(&app);
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    run(&app, entry).await
}

#[tauri::command]
pub async fn launcher_reindex(app: AppHandle) {
    rebuild(&app);
}

#[tauri::command]
pub async fn launcher_hide(app: AppHandle) {
    crate::windows_mgr::hide_launcher(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calc_works() {
        assert_eq!(calc("2+2*2"), Some(6.0));
        assert_eq!(calc("(1+2)*3"), Some(9.0));
        assert_eq!(calc("2^3^2"), Some(512.0));
        assert_eq!(calc("10/4"), Some(2.5));
        assert_eq!(calc("-3+5"), Some(2.0));
        assert_eq!(calc("1,5*2"), Some(3.0));
        assert_eq!(calc("= 7 x 6"), Some(42.0));
        assert_eq!(calc("42"), None);
        assert_eq!(calc("chrome"), None);
        assert_eq!(calc("1/0"), None);
        assert_eq!(fmt_num(2.5), "2.5");
        assert_eq!(fmt_num(6.0), "6");
        assert_eq!(fmt_num(1.0 / 3.0), "0.33333333");
    }

    #[test]
    fn fuzzy_ranks() {
        let exact = fuzzy("chrome", "Chrome").unwrap();
        let prefix = fuzzy("chr", "Chrome").unwrap();
        let mid = fuzzy("rome", "Google Chrome").unwrap();
        let sub = fuzzy("gch", "Google Chrome").unwrap();
        assert!(exact > prefix && prefix > mid && mid > sub, "{exact} {prefix} {mid} {sub}");
        assert!(fuzzy("vsc", "Visual Studio Code").unwrap() > 300);
        assert!(fuzzy("xyz", "Chrome").is_none());
        assert!(fuzzy("тел", "Telegram").is_none());
        assert!(fuzzy("тел", "Телеграм").is_some());
    }

    #[test]
    fn url_encoding() {
        assert_eq!(urlencode("a b&c"), "a+b%26c");
        assert_eq!(urlencode("я"), "%D1%8F");
    }

    #[test]
    fn dedup_by_title() {
        let e = |t: &str, p: &str| Entry { kind: "app".into(), title: t.into(), subtitle: "".into(), target: p.into(), aumid: None, icon: None, score: 0 };
        let v = dedup(vec![e("Chrome", "a"), e("chrome", "b"), e("Code", "c")]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].target, "a");
    }
}

static LAST_BUILD: Mutex<Option<std::time::Instant>> = Mutex::new(None);

pub fn rebuild_if_stale(app: &AppHandle) {
    let stale = LAST_BUILD.lock().map(|t| t.elapsed() > std::time::Duration::from_secs(600)).unwrap_or(true);
    if stale {
        *LAST_BUILD.lock() = Some(std::time::Instant::now());
        rebuild(app);
    }
}
