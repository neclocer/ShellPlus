//! Конфиг: по TOML-файлу на модуль в %APPDATA%\ShellPlus\.
//!
//! Секции хранятся как JSON-значения: так неизвестные поля не теряются при
//! сохранении, а недостающие подставляются из значений по умолчанию.

use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONFIG_VERSION: i64 = 1;

/// Все секции конфига. Каждая лежит в своём файле `<имя>.toml`.
pub const SECTIONS: &[&str] = &[
    "general", "island", "music", "weather", "servers", "dock", "widgets", "wallpaper", "clipboard",
    "screenshots", "mascot", "mods",
];

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("ShellPlus")
}

pub fn data_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("ShellPlus")
}

pub fn wheels_dir() -> PathBuf {
    config_dir().join("wheels")
}

pub fn default_section(name: &str) -> Value {
    let v = match name {
        "general" => json!({
            "theme": "dark",            // system | light | dark | time
            "preset": "glass",          // glass | graphite | neon
            "accent": "#7c5cff",
            "accent_from_cover": true,
            "blur": 24,
            "opacity": 0.72,
            "reduce_motion": "system",  // system | on | off
            "own_explorer": true,       // папки из ShellPlus (колесо, док) открывать в своём проводнике
            "autostart": false,
            // Проверять обновления по этому адресу (манифест JSON). После публикации на GitHub
            // Releases можно оставить raw-ссылку на update.json в репозитории.
            "update_url": "https://raw.githubusercontent.com/neclocer/ShellPlus/main/update.json",
            "auto_update_check": true,
            "font": "Segoe UI Variable",
            "light_from": "07:00",
            "dark_from": "19:00",
            "hotkeys": {
                "clipboard": "Alt+V",
                "screenshot": "Alt+Shift+S",
                "theme_toggle": "",
                "island_toggle": ""
            }
        }),
        "island" => json!({
            "enabled": true,
            "position": "center",       // center | left | right | bottom | custom (перетащили мышью)
            "custom_x": 0,
            "custom_y": 0,
            "yield": "maximized",       // off | ctrl | maximized: уступать место вкладкам браузера
            "monitor": 0,
            "offset_y": 8,
            "offset_x": 24,
            "collapsed_width": 200,
            "collapsed_height": 36,
            "expanded_width": 720,
            "expanded_height": 420,
            "radius": 22,
            "hide_mode": "never",       // fullscreen | games | always | never
            "collapse_delay_ms": 400,
            "show": {
                "time": true, "weather": true, "music": true,
                "timer": true, "mascot": false, "server": false
            },
            "tabs": ["home", "music", "weather", "clipboard", "servers"],
            "home": [
                {"id": "player", "kind": "player", "x": 0, "y": 0, "w": 4, "h": 2},
                {"id": "timer", "kind": "timer", "x": 4, "y": 0, "w": 2, "h": 1},
                {"id": "system", "kind": "system", "x": 4, "y": 1, "w": 2, "h": 1},
                {"id": "shot", "kind": "screenshot", "x": 0, "y": 2, "w": 2, "h": 1},
                {"id": "apps", "kind": "apps", "x": 2, "y": 2, "w": 4, "h": 1}
            ],
            "pinned_apps": []
        }),
        "music" => json!({
            "enabled": true,
            "lyrics": true,
            "lyrics_overlay": true,
            "lyrics_offset_ms": 0,
            "lyrics_position": "bottom-left", // bottom-left | bottom-center | center
            "lyrics_size": 34,
            "track_cards": true
        }),
        "weather" => json!({
            "enabled": true,
            "city": "",
            "lat": 0.0,
            "lon": 0.0,
            "units": "c",
            "refresh_min": 20
        }),
        "servers" => json!({
            "list": [],
            "snippets": [],
            "editor": "code",
            "upload_dir": "",
            "upload_url": "",
            "monitor_interval_s": 60
        }),
        "dock" => json!({
            "enabled": false,
            "pinned": [],
            "magnify": 1.6,
            "icon_size": 48,
            "autohide": true,
            "hide_taskbar": false,
            // При двух мониторах выключать в Windows «Показывать панель задач на всех дисплеях» (вернётся при выходе).
            "mm_off": true,
            "show_running": true,
            "show_start": true,         // кнопка «Пуск» слева
            "show_system": true,        // справа: трей, язык, сеть, громкость, часы
            "show_seconds": false
        }),
        "widgets" => json!({
            "enabled": false,
            "edit": false,
            "items": [
                {"id": "clock", "kind": "clock", "x": 0, "y": 0, "w": 2, "h": 1},
                {"id": "weather", "kind": "weather", "x": 2, "y": 0, "w": 2, "h": 2},
                {"id": "cpu", "kind": "cpu", "x": 0, "y": 1, "w": 1, "h": 1},
                {"id": "timer", "kind": "timer", "x": 1, "y": 1, "w": 1, "h": 1}
            ],
            "note": "",
            "style": "glass"            // glass | dots
        }),
        "wallpaper" => json!({
            "enabled": false,
            "kind": "video",            // video | image | shader | html
            "path": "",
            "shader": "waves",
            "fps": 30,
            "pause_fullscreen": true,
            "pause_covered": true,
            "pause_battery": true,
            "react_to_music": true,
            "mute": true
        }),
        "clipboard" => json!({
            "enabled": true,
            "max_items": 200,
            "save_images": true
        }),
        "screenshots" => json!({
            "folder": "",
            "copy_on_done": true,
            "upload_server": "",
            "upload_dir": "",
            "upload_url": ""
        }),
        "mods" => json!({
            "enabled": [],      // id включённых модов
            "settings": {}      // настройки по id: { "<id>": { ... } }
        }),
        "mascot" => json!({
            "enabled": false,
            "kind": "vrm",              // vrm | sprite
            "model": "",
            "scale": 1.0,
            "walk_speed": 1.0,
            "climb_windows": true,
            "peek": true,
            "fps_active": 30,
            "fps_idle": 10
        }),
        _ => json!({}),
    };
    let mut v = v;
    if let Value::Object(m) = &mut v {
        m.insert("version".into(), json!(CONFIG_VERSION));
    }
    v
}

/// Сливает `over` поверх `base` рекурсивно (объекты), остальное заменяется.
pub fn merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(bv) if bv.is_object() && v.is_object() => merge(bv, v),
                    _ => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

/// Убирает null, которые TOML не умеет хранить.
fn strip_nulls(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut out = Map::new();
            for (k, val) in m {
                if !val.is_null() {
                    out.insert(k.clone(), strip_nulls(val));
                }
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().filter(|x| !x.is_null()).map(strip_nulls).collect()),
        other => other.clone(),
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub sections: BTreeMap<String, Value>,
    /// Последнее содержимое, записанное нами: чтобы не реагировать на свои же записи.
    pub last_written: BTreeMap<String, String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ConfigError {
    pub file: String,
    pub message: String,
}

impl Config {
    pub fn load() -> (Config, Vec<ConfigError>) {
        let dir = config_dir();
        let _ = fs::create_dir_all(&dir);
        let _ = fs::create_dir_all(wheels_dir());
        let mut cfg = Config { sections: BTreeMap::new(), last_written: BTreeMap::new() };
        let mut errors = vec![];
        for name in SECTIONS {
            let mut value = default_section(name);
            let path = dir.join(format!("{name}.toml"));
            if path.exists() {
                match read_toml(&path) {
                    Ok(v) => merge(&mut value, &v),
                    Err(e) => errors.push(ConfigError { file: path.display().to_string(), message: e }),
                }
            }
            cfg.sections.insert(name.to_string(), value);
        }
        (cfg, errors)
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (k, v) in &self.sections {
            m.insert(k.clone(), v.clone());
        }
        Value::Object(m)
    }

    pub fn section(&self, name: &str) -> Value {
        self.sections.get(name).cloned().unwrap_or_else(|| default_section(name))
    }

    pub fn get(&self, section: &str, key: &str) -> Value {
        let mut cur = self.section(section);
        for part in key.split('.') {
            cur = cur.get(part).cloned().unwrap_or(Value::Null);
        }
        cur
    }

    pub fn get_bool(&self, section: &str, key: &str) -> bool {
        self.get(section, key).as_bool().unwrap_or(false)
    }

    pub fn get_str(&self, section: &str, key: &str) -> String {
        self.get(section, key).as_str().unwrap_or_default().to_string()
    }

    pub fn get_f64(&self, section: &str, key: &str) -> f64 {
        self.get(section, key).as_f64().unwrap_or(0.0)
    }

    /// Заменяет секцию (поверх значений по умолчанию) и пишет файл.
    pub fn set_section(&mut self, name: &str, value: Value) -> Result<(), String> {
        if !SECTIONS.contains(&name) {
            return Err(format!("Неизвестная секция {name}"));
        }
        let mut merged = default_section(name);
        merge(&mut merged, &value);
        if let Value::Object(m) = &mut merged {
            m.insert("version".into(), json!(CONFIG_VERSION));
        }
        let text = toml::to_string_pretty(&strip_nulls(&merged)).map_err(|e| e.to_string())?;
        let path = config_dir().join(format!("{name}.toml"));
        write_atomic(&path, &text)?;
        self.last_written.insert(name.to_string(), text);
        self.sections.insert(name.to_string(), merged);
        Ok(())
    }

    /// Перечитывает файл секции после внешней правки. Возвращает true, если что-то поменялось.
    pub fn reload_file(&mut self, path: &Path) -> Result<bool, ConfigError> {
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { return Ok(false) };
        if !SECTIONS.contains(&stem) || path.extension().and_then(|e| e.to_str()) != Some("toml") {
            return Ok(false);
        }
        let text = fs::read_to_string(path).unwrap_or_default();
        if self.last_written.get(stem) == Some(&text) {
            return Ok(false);
        }
        let parsed = parse_toml(&text)
            .map_err(|message| ConfigError { file: path.display().to_string(), message })?;
        let mut value = default_section(stem);
        merge(&mut value, &parsed);
        let changed = self.sections.get(stem) != Some(&value);
        self.sections.insert(stem.to_string(), value);
        self.last_written.insert(stem.to_string(), text);
        Ok(changed)
    }
}

fn parse_toml(text: &str) -> Result<Value, String> {
    let t: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    serde_json::to_value(t).map_err(|e| e.to_string())
}

fn read_toml(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse_toml(&text)
}

pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp~");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_unknown_and_defaults() {
        let mut base = default_section("island");
        let over = json!({"position": "left", "custom_field": 5, "show": {"time": false}});
        merge(&mut base, &over);
        assert_eq!(base["position"], "left");
        assert_eq!(base["custom_field"], 5);
        assert_eq!(base["show"]["time"], false);
        assert_eq!(base["show"]["weather"], true);
    }

    #[test]
    fn sections_roundtrip_toml() {
        for name in SECTIONS {
            let v = default_section(name);
            let text = toml::to_string_pretty(&strip_nulls(&v)).unwrap();
            let back = parse_toml(&text).unwrap();
            let mut d = default_section(name);
            merge(&mut d, &back);
            assert_eq!(d, v, "section {name}");
        }
    }
}
