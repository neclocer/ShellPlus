use crate::config::{self, Config};
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};

type R<T> = Result<T, String>;

pub const PROFILE_SECTIONS: &[&str] = &["general", "island", "music", "dock", "widgets", "wallpaper", "mascot"];

pub fn dir() -> PathBuf {
    config::config_dir().join("profiles")
}

fn active_file() -> PathBuf {
    config::data_dir().join("profile_active.txt")
}

pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.trim().to_lowercase().chars() {
        let m = match c {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'е' | 'ё' | 'э' => "e", 'ж' => "zh", 'з' => "z",
            'и' | 'й' | 'ы' => "i", 'к' => "k", 'л' => "l", 'м' => "m", 'н' => "n", 'о' => "o", 'п' => "p", 'р' => "r",
            'с' => "s", 'т' => "t", 'у' => "u", 'ф' => "f", 'х' => "h", 'ц' => "c", 'ч' => "ch", 'ш' => "sh", 'щ' => "sch",
            'ю' => "yu", 'я' => "ya", 'ь' | 'ъ' => "",
            c if c.is_ascii_alphanumeric() => {
                s.push(c);
                continue;
            }
            _ => "-",
        };
        s.push_str(m);
    }
    let mut out = String::new();
    for part in s.split('-').filter(|p| !p.is_empty()) {
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(part);
    }
    if out.is_empty() {
        out = "profile".into();
    }
    out.truncate(40);
    format!("p-{out}")
}

pub fn snapshot(cfg: &Config, sections: &[String]) -> Value {
    let mut m = Map::new();
    for s in sections {
        if PROFILE_SECTIONS.contains(&s.as_str()) {
            let mut v = cfg.section(s);
            if s == "general" {
                if let Value::Object(o) = &mut v {
                    o.remove("hotkeys");
                    o.remove("autostart");
                    o.remove("update_url");
                }
            }
            m.insert(s.clone(), v);
        }
    }
    Value::Object(m)
}

pub fn merge_into(current: &Value, saved: &Value) -> Value {
    let mut out = current.clone();
    config::merge(&mut out, saved);
    out
}

fn read(id: &str) -> R<Value> {
    if id.contains(['/', '\\', '.']) {
        return Err("Неверное имя профиля".into());
    }
    let text = std::fs::read_to_string(dir().join(format!("{id}.toml"))).map_err(|_| "Профиль не найден".to_string())?;
    config::parse_toml(&text)
}

fn write(id: &str, v: &Value) -> R<()> {
    let text = toml::to_string_pretty(&config::strip_nulls(v)).map_err(|e| e.to_string())?;
    config::write_atomic(&dir().join(format!("{id}.toml")), &text)
}

fn summary(id: &str, v: &Value) -> Value {
    let sections: Vec<String> = v["sections"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    json!({
        "id": id,
        "name": v["name"].as_str().unwrap_or(id),
        "icon": v["icon"].as_str().unwrap_or("Layers"),
        "color": v["color"].as_str().unwrap_or(""),
        "hotkey": v["hotkey"].as_str().unwrap_or(""),
        "sections": sections,
        "created": v["created"].as_i64().unwrap_or(0),
        "auto_apps": v["auto_apps"].as_array().cloned().unwrap_or_default(),
        "auto_time": v["auto_time"].as_str().unwrap_or(""),
        "wallpaper_kind": v["sections"]["wallpaper"]["kind"].as_str().unwrap_or(""),
        "wallpaper_on": v["sections"]["wallpaper"]["enabled"].as_bool(),
        "theme": v["sections"]["general"]["theme"].as_str().unwrap_or(""),
        "accent": v["sections"]["general"]["accent"].as_str().unwrap_or(""),
    })
}

pub fn list_full() -> Vec<(String, Value)> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("toml") {
                continue;
            }
            let Some(id) = p.file_stem().and_then(|s| s.to_str()).map(String::from) else { continue };
            if let Ok(v) = read(&id) {
                let mut meta = v.clone();
                if let Some(o) = meta.as_object_mut() {
                    o.remove("sections");
                }
                out.push((id, meta));
            }
        }
    }
    out
}

pub fn list() -> Vec<Value> {
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("toml") {
                continue;
            }
            let Some(id) = p.file_stem().and_then(|s| s.to_str()).map(String::from) else { continue };
            if let Ok(v) = read(&id) {
                out.push(summary(&id, &v));
            }
        }
    }
    out.sort_by_key(|v| v["created"].as_i64().unwrap_or(0));
    out
}

pub fn active() -> String {
    std::fs::read_to_string(active_file()).unwrap_or_default().trim().to_string()
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn save(app: &AppHandle, id: Option<String>, name: String, icon: String, color: String, sections: Vec<String>) -> R<Value> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Дай профилю имя".into());
    }
    let sections: Vec<String> = sections.into_iter().filter(|s| PROFILE_SECTIONS.contains(&s.as_str())).collect();
    if sections.is_empty() {
        return Err("Выбери хотя бы один раздел".into());
    }
    let id = match id.filter(|s| !s.is_empty()) {
        Some(id) => id,
        None => {
            let base = slug(&name);
            let mut id = base.clone();
            let mut n = 2;
            while dir().join(format!("{id}.toml")).exists() {
                id = format!("{base}-{n}");
                n += 1;
            }
            id
        }
    };
    let prev = read(&id).ok();
    let snap = snapshot(&app.state::<crate::AppState>().config.read(), &sections);
    let v = json!({
        "version": 1,
        "name": name,
        "icon": if icon.is_empty() { "Layers".to_string() } else { icon },
        "color": color,
        "hotkey": prev.as_ref().and_then(|p| p["hotkey"].as_str()).unwrap_or(""),
        "created": prev.as_ref().and_then(|p| p["created"].as_i64()).unwrap_or_else(now),
        "sections": snap,
    });
    write(&id, &v)?;
    let _ = app.emit("profiles://changed", list());
    Ok(summary(&id, &v))
}

pub fn apply(app: &AppHandle, id: &str) -> R<String> {
    let v = read(id)?;
    let name = v["name"].as_str().unwrap_or(id).to_string();
    let Some(secs) = v["sections"].as_object() else { return Err("Профиль пустой".into()) };
    for (s, saved) in secs {
        if !PROFILE_SECTIONS.contains(&s.as_str()) {
            continue;
        }
        let cur = app.state::<crate::AppState>().config.read().section(s);
        let mut next = merge_into(&cur, saved);
        if s == "general" {
            next["hotkeys"] = cur["hotkeys"].clone();
            next["autostart"] = cur["autostart"].clone();
        }
        if let Err(e) = crate::commands::apply_section(app, s, next) {
            tracing::warn!("профиль {id}: раздел {s}: {e}");
        }
    }
    let _ = config::write_atomic(&active_file(), id);
    let _ = app.emit("profiles://active", id);
    let _ = app.emit("island://notify", json!({"kind": "profile", "title": format!("Профиль «{name}»"), "body": "Включён", "icon": v["icon"].as_str().unwrap_or("Layers")}));
    tracing::info!("профиль {id} включён");
    Ok(name)
}

pub fn apply_by_name_or_id(app: &AppHandle, key: &str) -> R<String> {
    let key = key.trim();
    let all = list();
    let found = all
        .iter()
        .find(|p| p["id"].as_str() == Some(key))
        .or_else(|| all.iter().find(|p| p["name"].as_str().map(|n| n.eq_ignore_ascii_case(key) || n.to_lowercase() == key.to_lowercase()).unwrap_or(false)))
        .and_then(|p| p["id"].as_str().map(String::from))
        .ok_or_else(|| format!("Профиль «{key}» не найден"))?;
    apply(app, &found)
}

pub fn next(app: &AppHandle) -> R<String> {
    let all = list();
    if all.is_empty() {
        return Err("Профилей пока нет: сохрани первый в настройках".into());
    }
    let cur = active();
    let i = all.iter().position(|p| p["id"].as_str() == Some(cur.as_str())).map(|i| (i + 1) % all.len()).unwrap_or(0);
    apply(app, all[i]["id"].as_str().unwrap_or(""))
}

fn starter(cfg: &Config, name: &str) -> (Value, &'static str, &'static str) {
    let mut s = snapshot(cfg, &PROFILE_SECTIONS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let set = |s: &mut Value, sec: &str, key: &str, v: Value| {
        if let Some(o) = s.get_mut(sec).and_then(|x| x.as_object_mut()) {
            o.insert(key.into(), v);
        }
    };
    match name {
        "Работа" => {
            set(&mut s, "wallpaper", "enabled", json!(false));
            set(&mut s, "widgets", "enabled", json!(true));
            set(&mut s, "mascot", "enabled", json!(false));
            set(&mut s, "music", "lyrics_overlay", json!(false));
            set(&mut s, "general", "preset", json!("graphite"));
            (s, "Briefcase", "#38bdf8")
        }
        "Игры" => {
            set(&mut s, "wallpaper", "enabled", json!(false));
            set(&mut s, "widgets", "enabled", json!(false));
            set(&mut s, "mascot", "enabled", json!(false));
            set(&mut s, "dock", "enabled", json!(false));
            set(&mut s, "island", "hide_mode", json!("games"));
            set(&mut s, "music", "lyrics_overlay", json!(false));
            (s, "Gamepad2", "#f43f5e")
        }
        _ => {
            set(&mut s, "wallpaper", "enabled", json!(true));
            set(&mut s, "wallpaper", "kind", json!("visualizer"));
            set(&mut s, "music", "lyrics_overlay", json!(true));
            set(&mut s, "music", "visualizer", json!(true));
            set(&mut s, "general", "preset", json!("neon"));
            (s, "Music", "#a855f7")
        }
    }
}

pub fn create_starters(app: &AppHandle) -> R<Vec<Value>> {
    let cfg = app.state::<crate::AppState>().config.read().clone();
    for (i, name) in ["Работа", "Игры", "Музыка"].iter().enumerate() {
        let id = slug(name);
        if dir().join(format!("{id}.toml")).exists() {
            continue;
        }
        let (sections, icon, color) = starter(&cfg, name);
        let v = json!({"version": 1, "name": name, "icon": icon, "color": color, "hotkey": "", "created": now() + i as i64, "sections": sections});
        write(&id, &v)?;
    }
    let l = list();
    let _ = app.emit("profiles://changed", l.clone());
    Ok(l)
}

#[tauri::command]
pub async fn profiles_list() -> Value {
    json!({ "list": list(), "active": active() })
}

#[tauri::command]
pub async fn profile_save(app: AppHandle, id: Option<String>, name: String, icon: Option<String>, color: Option<String>, sections: Vec<String>) -> R<Value> {
    save(&app, id, name, icon.unwrap_or_default(), color.unwrap_or_default(), sections)
}

#[tauri::command]
pub async fn profile_apply(app: AppHandle, id: String) -> R<String> {
    apply(&app, &id)
}

#[tauri::command]
pub async fn profile_delete(app: AppHandle, id: String) -> R<()> {
    if id.contains(['/', '\\', '.']) {
        return Err("Неверное имя профиля".into());
    }
    std::fs::remove_file(dir().join(format!("{id}.toml"))).map_err(|e| e.to_string())?;
    let _ = app.emit("profiles://changed", list());
    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn profile_set_meta(app: AppHandle, id: String, name: Option<String>, icon: Option<String>, color: Option<String>, hotkey: Option<String>, auto_apps: Option<Vec<String>>, auto_time: Option<String>) -> R<()> {
    let mut v = read(&id)?;
    if let Some(a) = auto_apps {
        let clean: Vec<String> = a.into_iter().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).map(|s| if s.ends_with(".exe") { s } else { format!("{s}.exe") }).collect();
        v["auto_apps"] = json!(clean);
    }
    if let Some(t) = auto_time {
        if !t.trim().is_empty() && crate::auto::hhmm(&t).is_none() {
            return Err("Время в формате ЧЧ:ММ".into());
        }
        v["auto_time"] = json!(t.trim());
    }
    if let Some(n) = name.filter(|n| !n.trim().is_empty()) {
        v["name"] = json!(n.trim());
    }
    if let Some(i) = icon {
        v["icon"] = json!(i);
    }
    if let Some(c) = color {
        v["color"] = json!(c);
    }
    if let Some(h) = hotkey {
        v["hotkey"] = json!(h);
    }
    write(&id, &v)?;
    crate::hotkeys::register_all(&app);
    let _ = app.emit("profiles://changed", list());
    Ok(())
}

#[tauri::command]
pub async fn profile_starters(app: AppHandle) -> R<Vec<Value>> {
    create_starters(&app)
}

#[tauri::command]
pub async fn profile_export(id: String, path: String) -> R<()> {
    let v = read(&id)?;
    let path = if path.to_lowercase().ends_with(".shellprofile") { path } else { format!("{path}.shellprofile") };
    std::fs::write(&path, toml::to_string_pretty(&config::strip_nulls(&v)).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn profile_import(app: AppHandle, path: String) -> R<Value> {
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > 2 * 1024 * 1024 {
        return Err("Файл профиля слишком большой".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut v = config::parse_toml(&text).map_err(|e| format!("Это не файл профиля: {e}"))?;
    let name = v["name"].as_str().unwrap_or("Импорт").to_string();
    let Some(secs) = v["sections"].as_object().cloned() else { return Err("В файле нет настроек".into()) };
    let clean: Map<String, Value> = secs.into_iter().filter(|(k, _)| PROFILE_SECTIONS.contains(&k.as_str())).collect();
    v["sections"] = Value::Object(clean);
    v["hotkey"] = json!("");
    v["auto_apps"] = json!([]);
    v["auto_time"] = json!("");
    if let Some(g) = v["sections"].get_mut("general").and_then(|g| g.as_object_mut()) {
        g.remove("hotkeys");
        g.remove("autostart");
        g.remove("update_url");
    }
    let base = slug(&name);
    let mut id = base.clone();
    let mut n = 2;
    while dir().join(format!("{id}.toml")).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    v["created"] = json!(now());
    write(&id, &v)?;
    let _ = app.emit("profiles://changed", list());
    Ok(summary(&id, &v))
}

pub fn hotkeys() -> Vec<(String, String)> {
    list()
        .into_iter()
        .filter_map(|p| {
            let hk = p["hotkey"].as_str().unwrap_or("").trim().to_string();
            (!hk.is_empty()).then(|| (p["id"].as_str().unwrap_or("").to_string(), hk))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("Работа"), "p-rabota");
        assert_eq!(slug("  Game  mode!! "), "p-game-mode");
        assert_eq!(slug("???"), "p-profile");
        assert!(!slug("a/b\\c.d").contains(['/', '\\', '.']));
    }

    #[test]
    fn snapshot_skips_private_general_keys() {
        let (cfg, _) = (Config { sections: Default::default(), last_written: Default::default() }, ());
        let s = snapshot(&cfg, &["general".into(), "dock".into(), "servers".into()]);
        assert!(s.get("servers").is_none());
        assert!(s["general"].get("hotkeys").is_none());
        assert!(s["general"].get("autostart").is_none());
        assert_eq!(s["dock"]["enabled"], json!(false));
    }

    #[test]
    fn merge_keeps_current_extras() {
        let cur = json!({"a": 1, "b": {"x": 1, "y": 2}});
        let saved = json!({"b": {"x": 5}});
        assert_eq!(merge_into(&cur, &saved), json!({"a": 1, "b": {"x": 5, "y": 2}}));
    }

    #[test]
    fn profile_toml_roundtrip() {
        let cfg = Config { sections: Default::default(), last_written: Default::default() };
        let v = json!({"name": "Тест", "sections": snapshot(&cfg, &PROFILE_SECTIONS.iter().map(|s| s.to_string()).collect::<Vec<_>>())});
        let text = toml::to_string_pretty(&config::strip_nulls(&v)).unwrap();
        let back = config::parse_toml(&text).unwrap();
        assert_eq!(back["sections"]["island"]["tabs"], v["sections"]["island"]["tabs"]);
    }
}
