//! Модификации ShellPlus: пользовательские JavaScript-модули, которые меняют только
//! поверхности самой оболочки (остров, док, виджеты, обои). В чужие процессы Windows
//! они не лезут: мод работает в окне ShellPlus, через ограниченный набор возможностей.
//!
//! Один мод — один файл `<id>.js` в папке `mods`, с шапкой в комментарии:
//! ```text
//! // ==ShellPlusMod==
//! // @id          clock-seconds
//! // @name        Секунды на часах
//! // @description Показывает секунды в виджете часов
//! // @version     1.0.0
//! // @author      Никита
//! // @target      widgets
//! // @permissions clipboard, net
//! // ==/ShellPlusMod==
//! ```
//! Включённые моды и их настройки хранятся в секции конфига `mods`.

use crate::config::{config_dir, write_atomic};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

/// Поверхности, которые мод может менять.
pub const TARGETS: &[&str] = &["island", "dock", "widgets", "wallpaper"];
/// Возможности, которые мод может попросить (всё остальное ему недоступно).
pub const PERMISSIONS: &[&str] = &["music", "weather", "clipboard", "net"];

pub fn mods_dir() -> PathBuf {
    config_dir().join("mods")
}

#[derive(Debug, Clone, Serialize)]
pub struct ModInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub target: String,
    pub permissions: Vec<String>,
    pub enabled: bool,
    pub valid: bool,
    /// Что не так с шапкой, если мод не прошёл проверку.
    pub problem: String,
}

fn sanitize_id(id: &str) -> String {
    let s: String = id
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "mod".into() } else { s.to_lowercase() }
}

/// Читает шапку мода из его исходника. Возвращает поля и список проблем.
pub fn parse_header(source: &str) -> (std::collections::HashMap<String, String>, String) {
    use std::collections::HashMap;
    let mut fields = HashMap::new();
    let mut inside = false;
    let mut found_block = false;
    for line in source.lines() {
        let t = line.trim();
        if t.starts_with("// ==ShellPlusMod==") {
            inside = true;
            found_block = true;
            continue;
        }
        if t.starts_with("// ==/ShellPlusMod==") {
            break;
        }
        if inside {
            if let Some(rest) = t.strip_prefix("//") {
                let rest = rest.trim();
                if let Some(rest) = rest.strip_prefix('@') {
                    let mut parts = rest.splitn(2, char::is_whitespace);
                    if let Some(key) = parts.next() {
                        let val = parts.next().unwrap_or("").trim().to_string();
                        fields.insert(key.to_lowercase(), val);
                    }
                }
            }
        }
    }
    let problem = if !found_block {
        "нет шапки // ==ShellPlusMod== … // ==/ShellPlusMod==".to_string()
    } else if fields.get("name").map(|s| s.is_empty()).unwrap_or(true) {
        "в шапке нет @name".to_string()
    } else {
        match fields.get("target").map(|s| s.as_str()) {
            Some(t) if TARGETS.contains(&t) => String::new(),
            Some(t) => format!("@target «{t}» неизвестен (можно: {})", TARGETS.join(", ")),
            None => format!("в шапке нет @target (можно: {})", TARGETS.join(", ")),
        }
    };
    (fields, problem)
}

fn info_from_source(id: &str, source: &str, enabled: bool) -> ModInfo {
    let (f, problem) = parse_header(source);
    let perms: Vec<String> = f
        .get("permissions")
        .map(|s| s.split([',', ' ']).map(|p| p.trim().to_lowercase()).filter(|p| PERMISSIONS.contains(&p.as_str())).collect())
        .unwrap_or_default();
    ModInfo {
        id: id.to_string(),
        name: f.get("name").cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| id.to_string()),
        description: f.get("description").cloned().unwrap_or_default(),
        version: f.get("version").cloned().unwrap_or_else(|| "1.0.0".into()),
        author: f.get("author").cloned().unwrap_or_default(),
        target: f.get("target").cloned().unwrap_or_default(),
        permissions: perms,
        enabled,
        valid: problem.is_empty(),
        problem,
    }
}

fn enabled_set(app: &tauri::AppHandle) -> Vec<String> {
    use tauri::Manager;
    app.state::<crate::AppState>()
        .config
        .read()
        .get("mods", "enabled")
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

fn read_source(id: &str) -> Option<String> {
    fs::read_to_string(mods_dir().join(format!("{}.js", sanitize_id(id)))).ok()
}

/// Все моды из папки.
pub fn list(app: &tauri::AppHandle) -> Vec<ModInfo> {
    let en = enabled_set(app);
    let mut out = vec![];
    if let Ok(rd) = fs::read_dir(mods_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("js") {
                continue;
            }
            let Some(id) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            if let Ok(src) = fs::read_to_string(&p) {
                out.push(info_from_source(id, &src, en.iter().any(|x| x == id)));
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Исходники включённых и исправных модов для одной поверхности, в порядке имени.
pub fn for_target(app: &tauri::AppHandle, target: &str) -> Vec<Value> {
    let en = enabled_set(app);
    let mut items = vec![];
    for id in &en {
        let Some(src) = read_source(id) else { continue };
        let info = info_from_source(id, &src, true);
        if info.valid && info.target == target {
            let settings = app
                .state_settings(id);
            items.push(json!({
                "id": info.id,
                "name": info.name,
                "permissions": info.permissions,
                "settings": settings,
                "source": src,
            }));
        }
    }
    items
}

/// Шаблон нового мода для выбранной поверхности.
pub fn template(target: &str) -> String {
    let t = if TARGETS.contains(&target) { target } else { "island" };
    let id = format!("my-{t}-mod");
    format!(
        "// ==ShellPlusMod==\n\
         // @id          {id}\n\
         // @name        Моя модификация\n\
         // @description Что она делает, одной строкой\n\
         // @version     1.0.0\n\
         // @author      \n\
         // @target      {t}\n\
         // @permissions \n\
         // ==/ShellPlusMod==\n\
         \n\
         // shellplus — это всё, что доступно моду. В чужие программы Windows мод не лезет.\n\
         // shellplus.root     — свой слой поверх окна «{t}», сюда можно рисовать.\n\
         // shellplus.css(текст) — добавить стили.\n\
         // shellplus.on(событие, обработчик) — \"music\", \"weather\", \"audio\" (нужно разрешение).\n\
         // shellplus.settings — сохранённые настройки мода (объект).\n\
         // shellplus.log(...)  — записать в журнал ShellPlus.\n\
         // shellplus.onCleanup(фн) — вызвать при выключении мода.\n\
         \n\
         shellplus.css(`\n\
         .my-badge {{ position: fixed; left: 12px; bottom: 12px; padding: 4px 8px;\n\
           border-radius: 8px; background: rgba(0,0,0,.5); color: #fff; font: 12px sans-serif; }}\n\
         `);\n\
         \n\
         const el = document.createElement(\"div\");\n\
         el.className = \"my-badge\";\n\
         el.textContent = \"Привет из мода\";\n\
         shellplus.root.appendChild(el);\n\
         \n\
         shellplus.onCleanup(() => el.remove());\n"
    )
}

// --- Команды ---

type R<T> = Result<T, String>;

#[tauri::command]
pub async fn mods_list(app: tauri::AppHandle) -> Vec<ModInfo> {
    list(&app)
}

#[tauri::command]
pub async fn mods_get(app: tauri::AppHandle, id: String) -> R<Value> {
    let src = read_source(&id).ok_or("Мод не найден")?;
    let info = info_from_source(&sanitize_id(&id), &src, enabled_set(&app).iter().any(|x| *x == sanitize_id(&id)));
    Ok(json!({ "info": info, "source": src }))
}

#[tauri::command]
pub async fn mods_for_target(app: tauri::AppHandle, target: String) -> Vec<Value> {
    for_target(&app, &target)
}

#[tauri::command]
pub async fn mods_template(target: String) -> String {
    template(&target)
}

/// Сохранить мод. id берётся из шапки (@id); если файл переименовался, старый удаляется.
#[tauri::command]
pub async fn mods_save(app: tauri::AppHandle, id: String, source: String) -> R<ModInfo> {
    let (f, _) = parse_header(&source);
    let new_id = sanitize_id(f.get("id").map(|s| s.as_str()).filter(|s| !s.is_empty()).unwrap_or(&id));
    let dir = mods_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    write_atomic(&dir.join(format!("{new_id}.js")), &source)?;
    let old = sanitize_id(&id);
    if !old.is_empty() && old != new_id {
        let _ = fs::remove_file(dir.join(format!("{old}.js")));
        // перенести «включено» и настройки на новый id
        rename_in_config(&app, &old, &new_id);
    }
    let info = info_from_source(&new_id, &source, enabled_set(&app).iter().any(|x| *x == new_id));
    notify_target(&app, &info.target);
    Ok(info)
}

#[tauri::command]
pub async fn mods_create(target: String) -> R<ModInfo> {
    let src = template(&target);
    let (f, _) = parse_header(&src);
    let mut id = sanitize_id(f.get("id").map(|s| s.as_str()).unwrap_or("my-mod"));
    let dir = mods_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // не затираем уже существующий мод
    let mut n = 1;
    while dir.join(format!("{id}.js")).exists() {
        n += 1;
        id = format!("{}-{n}", sanitize_id(f.get("id").map(|s| s.as_str()).unwrap_or("my-mod")));
    }
    let src = src.replacen(f.get("id").map(|s| s.as_str()).unwrap_or(""), &id, 1);
    write_atomic(&dir.join(format!("{id}.js")), &src)?;
    Ok(info_from_source(&id, &src, false))
}

#[tauri::command]
pub async fn mods_delete(app: tauri::AppHandle, id: String) -> R<()> {
    let id = sanitize_id(&id);
    let src = read_source(&id);
    let _ = fs::remove_file(mods_dir().join(format!("{id}.js")));
    set_enabled_inner(&app, &id, false)?;
    if let Some(src) = src {
        notify_target(&app, &info_from_source(&id, &src, false).target);
    }
    Ok(())
}

#[tauri::command]
pub async fn mods_set_enabled(app: tauri::AppHandle, id: String, on: bool) -> R<()> {
    let id = sanitize_id(&id);
    set_enabled_inner(&app, &id, on)?;
    if let Some(src) = read_source(&id) {
        notify_target(&app, &info_from_source(&id, &src, on).target);
    }
    Ok(())
}

/// Сохранить настройки мода (объект), которые он сам читает из shellplus.settings.
#[tauri::command]
pub async fn mods_set_settings(app: tauri::AppHandle, id: String, settings: Value) -> R<()> {
    let id = sanitize_id(&id);
    let mut sec = section(&app);
    sec.entry("settings").or_insert(json!({}));
    if let Some(m) = sec.get_mut("settings").and_then(|v| v.as_object_mut()) {
        m.insert(id.clone(), settings);
    }
    crate::commands::apply_section(&app, "mods", Value::Object(sec))?;
    if let Some(src) = read_source(&id) {
        notify_target(&app, &info_from_source(&id, &src, true).target);
    }
    Ok(())
}

#[tauri::command]
pub async fn mods_open_dir(app: tauri::AppHandle) -> R<()> {
    let dir = mods_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = app;
    crate::system::imp::shell_execute(&dir.display().to_string(), "", "open", "", true)
}

// --- вспомогательное ---

fn section(app: &tauri::AppHandle) -> serde_json::Map<String, Value> {
    use tauri::Manager;
    app.state::<crate::AppState>().config.read().section("mods").as_object().cloned().unwrap_or_default()
}

fn set_enabled_inner(app: &tauri::AppHandle, id: &str, on: bool) -> R<()> {
    let mut sec = section(app);
    let list = sec.entry("enabled").or_insert(json!([]));
    let mut ids: Vec<String> = list.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    ids.retain(|x| x != id);
    if on {
        ids.push(id.to_string());
    }
    sec.insert("enabled".into(), json!(ids));
    crate::commands::apply_section(app, "mods", Value::Object(sec))
}

fn rename_in_config(app: &tauri::AppHandle, old: &str, new_id: &str) {
    let mut sec = section(app);
    if let Some(a) = sec.get_mut("enabled").and_then(|v| v.as_array_mut()) {
        for v in a.iter_mut() {
            if v.as_str() == Some(old) {
                *v = json!(new_id);
            }
        }
    }
    if let Some(m) = sec.get_mut("settings").and_then(|v| v.as_object_mut()) {
        if let Some(val) = m.remove(old) {
            m.insert(new_id.to_string(), val);
        }
    }
    let _ = crate::commands::apply_section(app, "mods", Value::Object(sec));
}

fn notify_target(app: &tauri::AppHandle, target: &str) {
    use tauri::Emitter;
    // Перезагрузить моды в нужном окне; слушает ModHost в интерфейсе.
    let _ = app.emit_to(target, "mods://changed", target);
    // wallpaper и island могут иметь отдельные окна — шлём и широко.
    let _ = app.emit("mods://changed", target);
}

/// Настройки одного мода из секции конфига.
trait StateSettings {
    fn state_settings(&self, id: &str) -> Value;
}
impl StateSettings for tauri::AppHandle {
    fn state_settings(&self, id: &str) -> Value {
        use tauri::Manager;
        self.state::<crate::AppState>()
            .config
            .read()
            .get("mods", &format!("settings.{id}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_header() {
        let src = "// ==ShellPlusMod==\n// @id x\n// @name Имя\n// @target island\n// @permissions music, net\n// ==/ShellPlusMod==\ncode();";
        let info = info_from_source("x", src, true);
        assert!(info.valid, "{}", info.problem);
        assert_eq!(info.name, "Имя");
        assert_eq!(info.target, "island");
        assert_eq!(info.permissions, vec!["music", "net"]);
    }

    #[test]
    fn rejects_bad_target() {
        let src = "// ==ShellPlusMod==\n// @name N\n// @target explorer\n// ==/ShellPlusMod==";
        let info = info_from_source("y", src, false);
        assert!(!info.valid);
    }

    #[test]
    fn template_is_valid() {
        for t in TARGETS {
            let (_, problem) = parse_header(&template(t));
            assert!(problem.is_empty(), "{t}: {problem}");
        }
    }
}
