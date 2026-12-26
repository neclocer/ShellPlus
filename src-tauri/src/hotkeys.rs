
use crate::{wheels, windows_mgr, AppState};
use std::collections::HashMap;
use std::str::FromStr;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

#[derive(Debug, Clone)]
pub enum Binding {
    Wheel { hotkey: String, wheels: Vec<(String, Vec<String>)> },
    Builtin(String),
    Profile(String),
}

pub fn parse(hotkey: &str) -> Result<Shortcut, String> {
    let fixed: Vec<String> = hotkey
        .split('+')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| match p.to_lowercase().as_str() {
            "ctrl" | "control" => "control".to_string(),
            "win" | "super" | "meta" => "super".to_string(),
            "esc" => "Escape".to_string(),
            "space" => "Space".to_string(),
            _ => p.to_string(),
        })
        .collect();
    Shortcut::from_str(&fixed.join("+")).map_err(|e| format!("Хоткей «{hotkey}» не распознан: {e}"))
}

static LAST_SIG: parking_lot::Mutex<String> = parking_lot::Mutex::new(String::new());

pub fn register_all(app: &AppHandle) {
    let gs = app.global_shortcut();
    let mut bindings: HashMap<u32, (Shortcut, Binding)> = HashMap::new();
    let mut errors = vec![];

    let list = app.state::<AppState>().wheels.read().clone();
    for w in &list {
        let Some(info) = wheels::info(w) else { continue };
        if info.hotkey.is_empty() {
            continue;
        }
        match parse(&info.hotkey) {
            Ok(sc) => {
                let entry = bindings
                    .entry(sc.id())
                    .or_insert_with(|| (sc, Binding::Wheel { hotkey: info.hotkey.clone(), wheels: vec![] }));
                if let Binding::Wheel { wheels, .. } = &mut entry.1 {
                    wheels.push((info.id.clone(), info.apps.clone()));
                }
            }
            Err(e) => errors.push(e),
        }
    }

    let general = app.state::<AppState>().config.read().section("general");
    if let Some(map) = general.get("hotkeys").and_then(|h| h.as_object()) {
        for (name, v) in map {
            let Some(hk) = v.as_str().filter(|s| !s.trim().is_empty()) else { continue };
            match parse(hk) {
                Ok(sc) => {
                    if bindings.contains_key(&sc.id()) {
                        errors.push(format!("Хоткей «{hk}» уже занят колесом"));
                    } else {
                        bindings.insert(sc.id(), (sc, Binding::Builtin(name.clone())));
                    }
                }
                Err(e) => errors.push(e),
            }
        }
    }

    for (id, hk) in crate::profiles::hotkeys() {
        match parse(&hk) {
            Ok(sc) => {
                if bindings.contains_key(&sc.id()) {
                    errors.push(format!("Хоткей «{hk}» профиля уже занят"));
                } else {
                    bindings.insert(sc.id(), (sc, Binding::Profile(id)));
                }
            }
            Err(e) => errors.push(e),
        }
    }

    let mut sig: Vec<String> = bindings
        .iter()
        .map(|(id, (_, b))| match b {
            Binding::Wheel { hotkey, wheels } => format!("{id}:{hotkey}:{wheels:?}"),
            Binding::Builtin(n) => format!("{id}:{n}"),
            Binding::Profile(p) => format!("{id}:profile:{p}"),
        })
        .collect();
    sig.sort();
    let sig = sig.join("|");
    if errors.is_empty() && *LAST_SIG.lock() == sig && !app.state::<AppState>().hotkeys.lock().is_empty() {
        let ids: HashMap<u32, Binding> = bindings.into_iter().map(|(k, (_, b))| (k, b)).collect();
        *app.state::<AppState>().hotkeys.lock() = ids;
        return;
    }
    *LAST_SIG.lock() = sig;
    let _ = gs.unregister_all();
    for (sc, b) in bindings.values() {
        if let Err(e) = gs.register(*sc) {
            let name = match b {
                Binding::Wheel { hotkey, .. } => hotkey.clone(),
                Binding::Builtin(n) => n.clone(),
                Binding::Profile(p) => format!("профиль {p}"),
            };
            errors.push(format!("Хоткей «{name}» занят другой программой: {e}"));
        }
    }
    let ids: HashMap<u32, Binding> = bindings.into_iter().map(|(k, (_, b))| (k, b)).collect();
    *app.state::<AppState>().hotkeys.lock() = ids;
    tracing::info!("хоткеи зарегистрированы: {}", app.state::<AppState>().hotkeys.lock().len());
    if !errors.is_empty() {
        tracing::warn!("хоткеи: {errors:?}");
        let _ = app.emit("hotkeys://errors", errors);
    }
}

fn pick_wheel(wheels: &[(String, Vec<String>)]) -> Option<String> {
    let exe = crate::system::foreground_exe_name();
    if let Some(exe) = &exe {
        if let Some((id, _)) = wheels.iter().find(|(_, apps)| apps.iter().any(|a| a == exe)) {
            return Some(id.clone());
        }
    }
    wheels.iter().find(|(_, apps)| apps.is_empty()).or(wheels.first()).map(|(id, _)| id.clone())
}

pub fn handle(app: &AppHandle, _sc: &Shortcut, ev: ShortcutEvent) {
    let binding = app.state::<AppState>().hotkeys.lock().get(&ev.id()).cloned();
    let Some(binding) = binding else { return };
    match (binding, ev.state()) {
        (Binding::Wheel { hotkey, wheels }, ShortcutState::Pressed) => {
            if let Some(id) = pick_wheel(&wheels) {
                windows_mgr::open_wheel(app, &id, &hotkey);
            }
        }
        (Binding::Wheel { .. }, ShortcutState::Released) => {
            let _ = app.emit_to("wheel", "wheel://release", ());
        }
        (Binding::Builtin(name), ShortcutState::Pressed) => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let action = crate::actions::Action::Builtin { name, arg: None };
                if let Err(e) = crate::actions::run(&app, action).await {
                    let _ = app.emit("island://notify", serde_json::json!({"kind": "error", "title": "Хоткей", "body": e}));
                }
            });
        }
        (Binding::Profile(id), ShortcutState::Pressed) => {
            let app = app.clone();
            std::thread::spawn(move || {
                if let Err(e) = crate::profiles::apply(&app, &id) {
                    let _ = app.emit("island://notify", serde_json::json!({"kind": "error", "title": "Профиль", "body": e}));
                }
            });
        }
        _ => {}
    }
}
