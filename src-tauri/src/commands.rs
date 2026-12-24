//! Команды, которые вызывают окна интерфейса. Окна только рисуют и просят ядро,
//! вся работа с файлами, системой и сетью — здесь.

use crate::actions::{self, Action};
use crate::{config, hotkeys, media, net, wheels, windows_mgr, AppState};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

type R<T> = Result<T, String>;

pub fn broadcast_config(app: &AppHandle) {
    let cfg = app.state::<AppState>().config.read().to_json();
    let _ = app.emit("config://changed", cfg);
}

/// Применяет изменённую секцию: сохраняет и включает или выключает модули.
pub fn apply_section(app: &AppHandle, name: &str, value: Value) -> R<()> {
    {
        let st = app.state::<AppState>();
        st.config.write().set_section(name, value)?;
    }
    after_section_change(app, name);
    broadcast_config(app);
    Ok(())
}

pub fn after_section_change(app: &AppHandle, name: &str) {
    match name {
        "general" => {
            hotkeys::register_all(app);
            sync_autostart(app);
        }
        "island" => {
            windows_mgr::position_island(app);
            windows_mgr::apply_island_visibility(app);
        }
        "music" => sync_lyrics_window(app),
        "weather" => app.state::<AppState>().weather_kick.notify_one(),
        _ => crate::desktop::apply(app, name),
    }
}

pub fn sync_lyrics_window(app: &AppHandle) {
    let (enabled, overlay) = {
        let st = app.state::<AppState>();
        let c = st.config.read();
        (c.get_bool("music", "enabled") && c.get_bool("music", "lyrics"), c.get_bool("music", "lyrics_overlay"))
    };
    if enabled && overlay {
        if let Ok(w) = windows_mgr::ensure_lyrics(app) {
            windows_mgr::position_lyrics(app);
            let _ = w.show();
        }
    } else if let Some(w) = app.get_webview_window("lyrics") {
        let _ = w.destroy();
    }
}

fn sync_autostart(app: &AppHandle) {
    use tauri_plugin_autostart::ManagerExt;
    let want = app.state::<AppState>().config.read().get_bool("general", "autostart");
    let al = app.autolaunch();
    let is = al.is_enabled().unwrap_or(false);
    if want && !is {
        if let Err(e) = al.enable() {
            tracing::warn!("автозапуск: {e}");
        }
    } else if !want && is {
        let _ = al.disable();
    }
}

pub fn switch_theme(app: &AppHandle, name: &str) -> R<()> {
    let mut g = app.state::<AppState>().config.read().section("general");
    let cur = g["theme"].as_str().unwrap_or("dark").to_string();
    let next = match name {
        "theme_light" => "light",
        "theme_dark" => "dark",
        _ => {
            if cur == "light" {
                "dark"
            } else {
                "light"
            }
        }
    };
    g["theme"] = json!(next);
    apply_section(app, "general", g)
}

pub fn toggle_section_flag(app: &AppHandle, section: &str, key: &str) -> R<()> {
    let mut s = app.state::<AppState>().config.read().section(section);
    let v = s[key].as_bool().unwrap_or(false);
    s[key] = json!(!v);
    apply_section(app, section, s)
}

pub fn reload_wheels(app: &AppHandle) {
    let list = wheels::list();
    *app.state::<AppState>().wheels.write() = list.clone();
    hotkeys::register_all(app);
    let _ = app.emit("wheels://changed", list);
}

// ---------------- Конфиг ----------------

#[tauri::command]
pub async fn get_config(app_h: tauri::AppHandle) -> Value {
    let state = tauri::Manager::state::<AppState>(&app_h);
    state.config.read().to_json()
}

#[tauri::command]
pub async fn set_config_section(app: AppHandle, section: String, value: Value) -> R<()> {
    apply_section(&app, &section, value)
}

#[tauri::command]
pub async fn reset_config_section(app: AppHandle, section: String) -> R<()> {
    apply_section(&app, &section, config::default_section(&section))
}

#[tauri::command]
pub async fn take_pending(app_h: tauri::AppHandle) -> Option<String> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    state.pending_section.lock().take()
}

// ---------------- Колёса ----------------

#[tauri::command]
pub async fn list_wheels(app_h: tauri::AppHandle) -> Vec<Value> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    state.wheels.read().clone()
}

#[tauri::command]
pub async fn save_wheel(app: AppHandle, wheel: Value) -> R<Value> {
    let saved = wheels::save(wheel)?;
    let id = saved["id"].as_str().unwrap_or("").to_string();
    app.state::<AppState>().wheel_written.lock().insert(id, serde_json::to_string_pretty(&saved).unwrap_or_default());
    reload_wheels(&app);
    Ok(saved)
}

#[tauri::command]
pub async fn delete_wheel(app: AppHandle, id: String) -> R<()> {
    wheels::delete(&id)?;
    reload_wheels(&app);
    Ok(())
}

#[tauri::command]
pub async fn import_wheel_text(app: AppHandle, text: String) -> R<Value> {
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("Это не файл колеса: {e}"))?;
    let saved = wheels::import_value(v)?;
    reload_wheels(&app);
    Ok(saved)
}

#[tauri::command]
pub async fn import_wheel_file(app: AppHandle, path: String) -> R<Value> {
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > 10 * 1024 * 1024 {
        return Err("Файл колеса слишком большой".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    import_wheel_text(app, text).await
}

#[tauri::command]
pub async fn export_wheel(app_h: tauri::AppHandle, id: String, path: String) -> R<()> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    let w = state
        .wheels
        .read()
        .iter()
        .find(|w| w["id"].as_str() == Some(id.as_str()))
        .cloned()
        .ok_or("Колесо не найдено")?;
    let path = if path.to_lowercase().ends_with(".wheel") { path } else { format!("{path}.wheel") };
    std::fs::write(&path, serde_json::to_string_pretty(&w).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

// ---------------- Действия и колесо ----------------

#[tauri::command]
pub async fn run_action(app: AppHandle, action: Action) -> R<String> {
    actions::run(&app, action).await
}

/// Выполнить действие из колеса: спрятать колесо, вернуть фокус программе пользователя, выполнить.
#[tauri::command]
pub async fn wheel_run(app: AppHandle, action: Action) -> R<String> {
    windows_mgr::hide_wheel(&app, true);
    if action.needs_focus() {
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    }
    let res = actions::run(&app, action).await;
    if let Err(e) = &res {
        let _ = app.emit("island://notify", json!({"kind": "error", "title": "Действие не выполнено", "body": e}));
    }
    res
}

#[tauri::command]
pub async fn wheel_hide(app: AppHandle) {
    windows_mgr::hide_wheel(&app, true);
}

#[tauri::command]
pub async fn builtin_actions() -> Vec<Value> {
    actions::BUILTINS.iter().map(|(id, label)| json!({"id": id, "label": label})).collect()
}

// ---------------- Окна ----------------

#[tauri::command]
pub async fn set_hit_rects(app: AppHandle, window: WebviewWindow, rects: Vec<windows_mgr::Rect>) {
    windows_mgr::set_hit_rects(&app, window.label(), rects);
}

#[tauri::command]
pub async fn set_passthrough(app: AppHandle, window: WebviewWindow, on: bool) {
    windows_mgr::set_passthrough(&app, window.label(), on);
}

#[tauri::command]
pub async fn open_window(app: AppHandle, kind: String, arg: Option<String>) -> R<()> {
    let arg = arg.unwrap_or_default();
    tracing::info!("открыть окно {kind} {arg}");
    let r = match kind.as_str() {
        "settings" => windows_mgr::open_settings(&app, &arg),
        "editor" => windows_mgr::open_editor(&app, &arg),
        "clipboard" => windows_mgr::open_clipboard(&app),
        other => windows_mgr::open_tool(&app, other, &arg),
    };
    r.map_err(|e| e.to_string())
}

/// Окно сообщает, что отрисовалось: показываем его без белой вспышки.
#[tauri::command]
pub async fn window_ready(app: AppHandle, window: WebviewWindow) {
    let label = window.label().to_string();
    tracing::info!("окно {label}: интерфейс готов");
    match label.as_str() {
        "island" => windows_mgr::apply_island_visibility(&app),
        "wheel" | "clipboard" => {}
        "shot" => {
            let _ = window.show();
            let _ = window.set_focus();
        }
        "lyrics" => {
            let _ = window.show();
        }
        l if crate::desktop::is_desktop_window(l) => crate::desktop::on_ready(&app, &window),
        _ => {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

// ---------------- Музыка ----------------

#[tauri::command]
pub async fn media_get(app_h: tauri::AppHandle) -> media::MediaState {
    let state = tauri::Manager::state::<AppState>(&app_h);
    state.media.state.lock().clone()
}

#[tauri::command]
pub async fn media_control(app_h: tauri::AppHandle, cmd: String, arg: Option<i64>) -> R<()> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    let c = media::MediaCmd::parse(&cmd, arg).ok_or("Неизвестная команда")?;
    state.media.tx.send(c).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn lyrics_get(title: String, artist: String, album: String, duration_ms: i64) -> R<net::Lyrics> {
    let r = lyrics_get_inner(&title, &artist, &album, duration_ms).await;
    match &r {
        Ok(l) => tracing::info!("текст песни «{artist} — {title}» ({} с): {}", duration_ms / 1000, if !l.synced.is_empty() { "синхронный" } else if l.plain.is_some() { "только обычный" } else { "не найден" }),
        Err(e) => tracing::warn!("текст песни «{artist} — {title}»: ошибка {e}"),
    }
    r
}

async fn lyrics_get_inner(title: &str, artist: &str, album: &str, duration_ms: i64) -> R<net::Lyrics> {
    net::lyrics(title, artist, album, duration_ms).await
}

// ---------------- Погода ----------------

#[tauri::command]
pub async fn weather_get(app_h: tauri::AppHandle) -> Option<net::Weather> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    state.weather.lock().clone()
}

#[tauri::command]
pub async fn weather_refresh(app_h: tauri::AppHandle) {
    let state = tauri::Manager::state::<AppState>(&app_h);
    state.weather_kick.notify_one();
}

#[tauri::command]
pub async fn geo_search(query: String) -> R<Vec<net::Place>> {
    net::geo_search(&query).await
}

pub fn start_weather_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let (enabled, lat, lon, city, f, every) = {
                let st = app.state::<AppState>();
                let c = st.config.read();
                (
                    c.get_bool("weather", "enabled"),
                    c.get_f64("weather", "lat"),
                    c.get_f64("weather", "lon"),
                    c.get_str("weather", "city"),
                    c.get_str("weather", "units") == "f",
                    c.get_f64("weather", "refresh_min").clamp(5.0, 180.0),
                )
            };
            if enabled && !(lat == 0.0 && lon == 0.0) {
                match net::weather(lat, lon, &city, f).await {
                    Ok(w) => {
                        *app.state::<AppState>().weather.lock() = Some(w.clone());
                        let _ = app.emit("weather://update", w);
                    }
                    Err(e) => tracing::warn!("погода: {e}"),
                }
            }
            let kick = app.state::<AppState>().weather_kick.clone();
            tokio::select! {
                _ = tokio::time::sleep(std::time::Duration::from_secs_f64(every * 60.0)) => {}
                _ = kick.notified() => {}
            }
        }
    });
}

// ---------------- Разное ----------------

#[tauri::command]
pub async fn app_info(app: AppHandle) -> Value {
    json!({
        "version": app.package_info().version.to_string(),
        "config_dir": config::config_dir(),
        "data_dir": config::data_dir(),
        "windows": cfg!(windows),
    })
}

#[tauri::command]
pub async fn open_config_dir() -> R<()> {
    crate::system::imp::shell_execute(&config::config_dir().display().to_string(), "", "open", "", true)
}

#[tauri::command]
pub async fn quit_app(app: AppHandle) {
    tracing::info!("выход по команде из интерфейса");
    crate::shutdown(&app);
    app.exit(0);
}

#[tauri::command]
pub async fn js_log(window: WebviewWindow, level: String, message: String) {
    match level.as_str() {
        "error" => tracing::error!("[{}] {message}", window.label()),
        "warn" => tracing::warn!("[{}] {message}", window.label()),
        _ => tracing::info!("[{}] {message}", window.label()),
    }
}

/// Читает картинку (иконку) и возвращает data:URL — для встраивания в колесо.
#[tauri::command]
pub async fn read_image_data_url(path: String) -> R<String> {
    use base64::Engine;
    let lower = path.to_lowercase();
    let mime = if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else {
        return Err("Поддерживаются PNG, SVG, JPG, WebP, ICO и GIF".into());
    };
    let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > 2 * 1024 * 1024 {
        return Err("Картинка больше 2 МБ".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[tauri::command]
pub async fn foreground_app() -> Option<String> {
    crate::system::foreground_exe_name()
}

#[tauri::command]
pub async fn fullscreen_state(app_h: tauri::AppHandle) -> crate::system::FullscreenState {
    let state = tauri::Manager::state::<AppState>(&app_h);
    *state.fullscreen.lock()
}

#[tauri::command]
pub async fn wheel_is_open(app_h: tauri::AppHandle) -> bool {
    let state = tauri::Manager::state::<AppState>(&app_h);
    state.wheel_open.load(Ordering::SeqCst)
}

/// Команда маскоту из его окна: drag_start, drag_end, jump, sit.
#[tauri::command]
pub async fn mascot_cmd(app: AppHandle, cmd: String) {
    crate::mascot::command(&app, cmd);
}

/// Импорт обоев Wallpaper Engine из папки (или по пути к project.json).
#[tauri::command]
pub async fn we_import(path: String) -> R<crate::we::ImportResult> {
    tracing::info!("импорт обоев Wallpaper Engine: {path}");
    let r = tauri::async_runtime::spawn_blocking(move || crate::we::import(&path)).await.map_err(|e| e.to_string())?;
    if let Err(e) = &r {
        tracing::warn!("импорт обоев: {e}");
    }
    r
}

/// Файл распакованных обоев Wallpaper Engine (картинки и описание сцены) — только из папки ShellPlus\we.
#[tauri::command]
pub async fn we_file(path: String) -> R<tauri::ipc::Response> {
    let base = crate::config::data_dir().join("we");
    let p = std::path::PathBuf::from(&path);
    let real = p.canonicalize().map_err(|e| e.to_string())?;
    let base = base.canonicalize().map_err(|e| e.to_string())?;
    if !real.starts_with(&base) {
        return Err("этот файл не из папки обоев".into());
    }
    let bytes = tokio::fs::read(&real).await.map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Начать перетаскивание острова (кнопка мыши зажата на нём и курсор сдвинулся).
#[tauri::command]
pub async fn island_drag(app: AppHandle) {
    windows_mgr::island_drag(&app);
}

#[tauri::command]
pub async fn island_set_open(app: AppHandle, open: bool) {
    *app.state::<AppState>().island_open.lock() = open;
}
