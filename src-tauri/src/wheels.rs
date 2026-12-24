//! Колёса: каждое колесо — отдельный JSON-файл `<id>.wheel` в папке wheels.
//! Схему колеса знает интерфейс, ядру нужны только id, хоткей и привязка к программам,
//! поэтому файл хранится как есть и неизвестные поля не теряются.

use crate::config::{wheels_dir, write_atomic};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

pub const WHEEL_VERSION: i64 = 1;

#[derive(Debug, Clone)]
pub struct WheelInfo {
    pub id: String,
    pub hotkey: String,
    pub apps: Vec<String>,
}

pub fn info(w: &Value) -> Option<WheelInfo> {
    let id = w.get("id")?.as_str()?.to_string();
    let hotkey = w.get("hotkey").and_then(|h| h.as_str()).unwrap_or("").trim().to_string();
    let apps = w
        .get("apps")
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect())
        .unwrap_or_default();
    Some(WheelInfo { id, hotkey, apps })
}

fn sanitize_id(id: &str) -> String {
    let s: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if s.is_empty() { "wheel".into() } else { s }
}

pub fn path_for(id: &str) -> std::path::PathBuf {
    wheels_dir().join(format!("{}.wheel", sanitize_id(id)))
}

/// Проверяет и чинит колесо: id, версия, обязательные поля.
pub fn normalize(mut w: Value) -> Result<Value, String> {
    let obj = w.as_object_mut().ok_or("Файл колеса должен быть объектом JSON")?;
    let version = obj.get("version").and_then(|v| v.as_i64()).unwrap_or(WHEEL_VERSION);
    if version > WHEEL_VERSION {
        return Err(format!(
            "Колесо сделано в более новой версии программы (версия файла {version})"
        ));
    }
    obj.insert("version".into(), json!(WHEEL_VERSION));
    if obj.get("id").and_then(|v| v.as_str()).map(|s| s.is_empty()).unwrap_or(true) {
        obj.insert("id".into(), json!(new_id()));
    }
    let id = sanitize_id(obj["id"].as_str().unwrap_or("wheel"));
    obj.insert("id".into(), json!(id));
    obj.entry("name").or_insert(json!("Колесо"));
    obj.entry("hotkey").or_insert(json!(""));
    obj.entry("apps").or_insert(json!([]));
    obj.entry("items").or_insert(json!([]));
    if !obj["items"].is_array() {
        return Err("Поле items должно быть списком".into());
    }
    Ok(w)
}

pub fn new_id() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("w{ms:x}")
}

pub fn list() -> Vec<Value> {
    let mut out = vec![];
    let Ok(rd) = fs::read_dir(wheels_dir()) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("wheel") {
            continue;
        }
        match load_file(&p) {
            Ok(w) => out.push(w),
            Err(err) => tracing::warn!("колесо {} не прочитано: {err}", p.display()),
        }
    }
    out.sort_by(|a, b| {
        let ka = a.get("order").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let kb = b.get("order").and_then(|v| v.as_f64()).unwrap_or(0.0);
        ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

pub fn load_file(p: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(p).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("строка {}: {e}", e.line()))?;
    normalize(v)
}

pub fn save(w: Value) -> Result<Value, String> {
    let w = normalize(w)?;
    let id = w["id"].as_str().unwrap_or("wheel").to_string();
    let text = serde_json::to_string_pretty(&w).map_err(|e| e.to_string())?;
    write_atomic(&path_for(&id), &text)?;
    Ok(w)
}

pub fn delete(id: &str) -> Result<(), String> {
    let p = path_for(id);
    if p.exists() {
        fs::remove_file(p).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Импорт: если колесо с таким id уже есть, получает новый id.
pub fn import_value(w: Value) -> Result<Value, String> {
    let mut w = normalize(w)?;
    let id = w["id"].as_str().unwrap_or("").to_string();
    if path_for(&id).exists() {
        w["id"] = json!(new_id());
        // Хоткей импортированного колеса может совпасть с существующим — оставляем пустым.
        w["hotkey"] = json!("");
    }
    save(w)
}

pub fn ensure_default() {
    let _ = fs::create_dir_all(wheels_dir());
    if list().is_empty() {
        let w = json!({
            "version": WHEEL_VERSION,
            "id": "main",
            "name": "Основное",
            "hotkey": "Alt+Q",
            "apps": [],
            "color": "#7c5cff",
            "items": []
        });
        let _ = save(w);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_fills_fields() {
        let w = normalize(json!({"name": "x"})).unwrap();
        assert!(w["id"].as_str().unwrap().starts_with('w'));
        assert_eq!(w["version"], 1);
        assert!(w["items"].is_array());
    }

    #[test]
    fn normalize_rejects_future_version() {
        assert!(normalize(json!({"version": 99})).is_err());
    }

    #[test]
    fn info_reads_apps_lowercase() {
        let i = info(&json!({"id": "a", "hotkey": "Alt+W", "apps": ["Code.exe"]})).unwrap();
        assert_eq!(i.apps, vec!["code.exe".to_string()]);
    }
}
