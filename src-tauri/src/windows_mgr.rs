//! Окна оболочки: создание, расположение, «клики сквозь пустые места»,
//! открытие колеса у курсора, слежение за полноэкранными приложениями.

use crate::AppState;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, Monitor, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

pub const WHEEL_SIZE: f64 = 760.0;

/// Прямоугольник в логических пикселях относительно окна: [x, y, w, h].
pub type Rect = [f64; 4];

#[derive(Default)]
pub struct HitEntry {
    pub rects: Vec<Rect>,
    pub passthrough: Option<bool>,
}

fn url() -> WebviewUrl {
    WebviewUrl::App("index.html".into())
}

fn overlay_builder<'a>(app: &'a AppHandle, label: &'a str, w: f64, h: f64) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    WebviewWindowBuilder::new(app, label, url())
        .title("ShellPlus")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .inner_size(w, h)
}

/// Монитор по номеру из настроек (0 — основной).
pub fn monitor_by_index(app: &AppHandle, index: i64) -> Option<Monitor> {
    let primary = app.primary_monitor().ok().flatten();
    if index <= 0 {
        return primary.or_else(|| app.available_monitors().ok()?.into_iter().next());
    }
    let mons = app.available_monitors().ok()?;
    mons.into_iter().nth(index as usize).or(primary)
}

fn monitor_at(app: &AppHandle, x: f64, y: f64) -> Option<Monitor> {
    if let Ok(Some(m)) = app.monitor_from_point(x, y) {
        return Some(m);
    }
    app.primary_monitor().ok().flatten()
}

// ---------------- Остров ----------------

pub fn island_window_size(app: &AppHandle) -> (f64, f64) {
    let st = app.state::<AppState>();
    let cfg = st.config.read();
    let ew = cfg.get_f64("island", "expanded_width").clamp(360.0, 1400.0);
    let eh = cfg.get_f64("island", "expanded_height").clamp(200.0, 900.0);
    let oy = cfg.get_f64("island", "offset_y").clamp(0.0, 400.0);
    // Запас по краям под тени и «надувание» карточек событий.
    (ew + 120.0, eh + oy + 90.0)
}

pub fn ensure_island(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window("island") {
        return Ok(w);
    }
    let (w, h) = island_window_size(app);
    let win = overlay_builder(app, "island", w, h).always_on_top(true).focusable(true).build()?;
    position_island(app);
    set_passthrough(app, "island", true);
    Ok(win)
}

pub fn position_island(app: &AppHandle) {
    let Some(win) = app.get_webview_window("island") else { return };
    let (w, h) = island_window_size(app);
    let st = app.state::<AppState>();
    let (pos, mon_idx, ox) = {
        let cfg = st.config.read();
        (cfg.get_str("island", "position"), cfg.get("island", "monitor").as_i64().unwrap_or(0), cfg.get_f64("island", "offset_x"))
    };
    let Some(mon) = monitor_by_index(app, mon_idx) else { return };
    let s = mon.scale_factor();
    let mp = mon.position();
    let ms = mon.size();
    let _ = win.set_size(LogicalSize::new(w, h));
    let width_phys = w * s;
    let (cx, cy, oy) = {
        let cfg = st.config.read();
        (cfg.get_f64("island", "custom_x"), cfg.get_f64("island", "custom_y"), cfg.get_f64("island", "offset_y").clamp(0.0, 400.0))
    };
    let x = match pos.as_str() {
        "left" => mp.x as f64 + ox * s - 60.0 * s,
        "right" => mp.x as f64 + ms.width as f64 - width_phys - ox * s + 60.0 * s,
        // Своё место: custom_x — центр острова, custom_y — его верх (логические px от угла монитора).
        "custom" => mp.x as f64 + cx * s - width_phys / 2.0,
        _ => mp.x as f64 + (ms.width as f64 - width_phys) / 2.0,
    };
    let y = match pos.as_str() {
        "bottom" => mp.y as f64 + ms.height as f64 - h * s,
        "custom" => mp.y as f64 + (cy - oy) * s,
        _ => mp.y as f64,
    };
    let _ = win.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

/// Перетаскивание острова мышью: окно едет за курсором, пока зажата кнопка, потом место запоминается.
/// Отпущенный у верхнего края по центру остров встаёт обратно «сверху по центру».
pub fn island_drag(app: &AppHandle) {
    let Some(win) = app.get_webview_window("island") else { return };
    let (Ok(start), Ok(cur0)) = (win.outer_position(), app.cursor_position()) else { return };
    let grab = (cur0.x - start.x as f64, cur0.y - start.y as f64);
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(win) = app.get_webview_window("island") else { return };
        let t0 = std::time::Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(12));
            let Ok(c) = app.cursor_position() else { break };
            let _ = win.set_position(PhysicalPosition::new((c.x - grab.0).round() as i32, (c.y - grab.1).round() as i32));
            if !crate::system::imp::mouse_left_down() || t0.elapsed().as_secs() > 30 {
                break;
            }
        }
        let (Ok(p), Ok(sz), Ok(s)) = (win.outer_position(), win.outer_size(), win.scale_factor()) else { return };
        let mon = win.current_monitor().ok().flatten().or_else(|| app.primary_monitor().ok().flatten());
        let Some(mon) = mon else { return };
        let mp = mon.position();
        let ms = mon.size();
        let st = app.state::<AppState>();
        let mut isl = st.config.read().section("island");
        let oy = isl["offset_y"].as_f64().unwrap_or(8.0);
        let cx = ((p.x - mp.x) as f64 + sz.width as f64 / 2.0) / s;
        let cy = (p.y - mp.y) as f64 / s + oy;
        let mw = ms.width as f64 / s;
        if (cx - mw / 2.0).abs() < 60.0 && cy < oy + 40.0 {
            isl["position"] = serde_json::json!("center");
        } else {
            isl["position"] = serde_json::json!("custom");
            isl["custom_x"] = serde_json::json!(cx.round());
            isl["custom_y"] = serde_json::json!(cy.max(0.0).round());
        }
        if let Some(i) = app.available_monitors().ok().and_then(|v| v.iter().position(|m| m.position() == mp)) {
            isl["monitor"] = serde_json::json!(i);
        }
        let _ = crate::commands::apply_section(&app, "island", isl);
    });
}

// ---------------- Колесо ----------------

pub fn ensure_wheel(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window("wheel") {
        return Ok(w);
    }
    overlay_builder(app, "wheel", WHEEL_SIZE, WHEEL_SIZE).always_on_top(true).focusable(true).build()
}

/// Показывает колесо `wheel_id` центром у курсора.
pub fn open_wheel(app: &AppHandle, wheel_id: &str, hotkey: &str) {
    let st = app.state::<AppState>();
    if st.wheel_open.swap(true, Ordering::SeqCst) {
        return;
    }
    st.prev_foreground.store(crate::system::imp::foreground_hwnd(), Ordering::SeqCst);
    let Ok(win) = ensure_wheel(app) else { return };
    let cur = app.cursor_position().unwrap_or(PhysicalPosition::new(0.0, 0.0));
    let mon = monitor_at(app, cur.x, cur.y);
    let s = mon.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
    let size = WHEEL_SIZE * s;
    let (mut x, mut y) = (cur.x - size / 2.0, cur.y - size / 2.0);
    if let Some(m) = &mon {
        let (mx, my) = (m.position().x as f64, m.position().y as f64);
        let (mw, mh) = (m.size().width as f64, m.size().height as f64);
        x = x.clamp(mx, (mx + mw - size).max(mx));
        y = y.clamp(my, (my + mh - size).max(my));
    }
    let _ = win.set_size(LogicalSize::new(WHEEL_SIZE, WHEEL_SIZE));
    let _ = win.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    // Центр колеса внутри окна (логические px): у края экрана колесо смещается.
    let cx = (cur.x - x) / s;
    let cy = (cur.y - y) / s;
    let _ = win.emit_to(
        "wheel",
        "wheel://open",
        serde_json::json!({"wheelId": wheel_id, "cx": cx, "cy": cy, "hotkey": hotkey}),
    );
    let _ = win.show();
    let _ = win.set_focus();
}

pub fn hide_wheel(app: &AppHandle, restore_focus: bool) {
    let st = app.state::<AppState>();
    st.wheel_open.store(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("wheel") {
        let _ = w.hide();
    }
    if restore_focus {
        crate::system::imp::set_foreground(st.prev_foreground.load(Ordering::SeqCst));
    }
}

// ---------------- Текст песни поверх экрана ----------------

pub fn ensure_lyrics(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window("lyrics") {
        return Ok(w);
    }
    let win = overlay_builder(app, "lyrics", 1100.0, 460.0).always_on_bottom(true).focusable(false).build()?;
    let _ = win.set_ignore_cursor_events(true);
    position_lyrics(app);
    Ok(win)
}

pub fn position_lyrics(app: &AppHandle) {
    let Some(win) = app.get_webview_window("lyrics") else { return };
    let pos = app.state::<AppState>().config.read().get_str("music", "lyrics_position");
    let Some(mon) = monitor_by_index(app, 0) else { return };
    let s = mon.scale_factor();
    let wa = mon.work_area();
    let (w, h) = (1100.0 * s, 460.0 * s);
    let (x, y) = match pos.as_str() {
        "bottom-center" => (wa.position.x as f64 + (wa.size.width as f64 - w) / 2.0, wa.position.y as f64 + wa.size.height as f64 - h - 40.0 * s),
        "center" => (wa.position.x as f64 + (wa.size.width as f64 - w) / 2.0, wa.position.y as f64 + (wa.size.height as f64 - h) / 2.0),
        _ => (wa.position.x as f64 + 64.0 * s, wa.position.y as f64 + wa.size.height as f64 - h - 40.0 * s),
    };
    let _ = win.set_position(PhysicalPosition::new(x as i32, y as i32));
}

pub fn toggle_lyrics(app: &AppHandle) {
    let st = app.state::<AppState>();
    let mut music = st.config.read().section("music");
    let on = !music["lyrics_overlay"].as_bool().unwrap_or(false);
    music["lyrics_overlay"] = serde_json::json!(on);
    let _ = crate::commands::apply_section(app, "music", music);
}

// ---------------- Обычные окна по требованию ----------------

/// Выполняет работу с окнами отдельной задачей, а не внутри обработчика события
/// (трей, второй запуск): создание WebView2 из обработчика может намертво заблокировать цикл событий.
pub fn later(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let a = app.clone();
    tauri::async_runtime::spawn(async move { f(&a) });
}

/// Страховка: если интерфейс окна не сообщил о готовности (ошибка скрипта, медленный старт),
/// показываем окно через 4 секунды, чтобы оно не оставалось невидимым.
pub fn show_fallback(app: &AppHandle, label: &str) {
    let app = app.clone();
    let label = label.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        if let Some(w) = app.get_webview_window(&label) {
            if !w.is_visible().unwrap_or(true) {
                tracing::warn!("окно {label} не сообщило о готовности, показываем как есть");
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
    });
}

fn app_window(app: &AppHandle, label: &str, title: &str, w: f64, h: f64, min: (f64, f64)) -> tauri::Result<WebviewWindow> {
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(win);
    }
    let win = WebviewWindowBuilder::new(app, label, url())
        .title(title)
        .transparent(true)
        .decorations(false)
        .shadow(true)
        .resizable(true)
        .inner_size(w, h)
        .min_inner_size(min.0, min.1)
        .center()
        .visible(false)
        .disable_drag_drop_handler()
        .build()?;
    apply_material(&win);
    tracing::info!("окно {label} создано");
    show_fallback(app, label);
    Ok(win)
}

/// Акрил или Mica под окном (Windows 10/11).
pub fn apply_material(win: &WebviewWindow) {
    #[cfg(windows)]
    {
        if window_vibrancy::apply_mica(win, Some(true)).is_err() {
            let _ = window_vibrancy::apply_acrylic(win, Some((18, 18, 24, 160)));
        }
    }
    #[cfg(not(windows))]
    let _ = win;
}

pub fn open_settings(app: &AppHandle, section: &str) -> tauri::Result<()> {
    let existed = app.get_webview_window("settings").is_some();
    let win = app_window(app, "settings", "ShellPlus — настройки", 1120.0, 760.0, (860.0, 560.0))?;
    if !section.is_empty() {
        let _ = win.emit_to("settings", "settings://section", section);
    }
    if !existed {
        app.state::<AppState>().pending_section.lock().replace(section.to_string());
    }
    Ok(())
}

pub fn open_editor(app: &AppHandle, wheel_id: &str) -> tauri::Result<()> {
    let existed = app.get_webview_window("editor").is_some();
    let win = app_window(app, "editor", "ShellPlus — редактор колёс", 1380.0, 860.0, (1000.0, 640.0))?;
    if existed && !wheel_id.is_empty() {
        let _ = win.emit_to("editor", "editor://open", wheel_id);
    } else if !wheel_id.is_empty() {
        app.state::<AppState>().pending_section.lock().replace(wheel_id.to_string());
    }
    Ok(())
}

pub fn open_tool(app: &AppHandle, kind: &str, arg: &str) -> tauri::Result<()> {
    let (title, w, h) = match kind {
        "terminal" => ("ShellPlus — терминал", 1000.0, 640.0),
        "files" => ("ShellPlus — файлы серверов", 1280.0, 780.0),
        "themes" => ("ShellPlus — выбор дизайна", 1100.0, 720.0),
        "explorer" => ("ShellPlus — проводник", 1180.0, 740.0),
        _ => ("ShellPlus", 900.0, 600.0),
    };
    let existed = app.get_webview_window(kind).is_some();
    let win = app_window(app, kind, title, w, h, (640.0, 420.0))?;
    if !arg.is_empty() {
        if existed {
            let _ = win.emit_to(kind, "tool://arg", arg);
        } else {
            app.state::<AppState>().pending_section.lock().replace(arg.to_string());
        }
    }
    Ok(())
}

pub fn open_clipboard(app: &AppHandle) -> tauri::Result<()> {
    let label = "clipboard";
    let st = app.state::<AppState>();
    if app.get_webview_window(label).map(|w| !w.is_focused().unwrap_or(false)).unwrap_or(true) {
        st.prev_foreground.store(crate::system::imp::foreground_hwnd(), Ordering::SeqCst);
    }
    let win = match app.get_webview_window(label) {
        Some(w) => w,
        None => overlay_builder(app, label, 520.0, 620.0).always_on_top(true).focusable(true).build()?,
    };
    // У курсора, но в пределах экрана.
    let cur = app.cursor_position().unwrap_or(PhysicalPosition::new(0.0, 0.0));
    if let Some(m) = monitor_at(app, cur.x, cur.y) {
        let s = m.scale_factor();
        let wa = m.work_area();
        let (w, h) = (520.0 * s, 620.0 * s);
        let x = (cur.x - w / 2.0).clamp(wa.position.x as f64, wa.position.x as f64 + wa.size.width as f64 - w);
        let y = (cur.y - 40.0 * s).clamp(wa.position.y as f64, wa.position.y as f64 + wa.size.height as f64 - h);
        let _ = win.set_position(PhysicalPosition::new(x as i32, y as i32));
    }
    let _ = win.emit_to(label, "clipboard://open", ());
    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

pub fn toggle_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let st = app.state::<AppState>();
        if w.is_visible().unwrap_or(false) {
            if label == "island" {
                st.island_user_hidden.store(true, Ordering::SeqCst);
            }
            let _ = w.hide();
        } else {
            if label == "island" {
                st.island_user_hidden.store(false, Ordering::SeqCst);
            }
            let _ = w.show();
        }
    }
}

// ---------------- Клики сквозь пустые места ----------------

pub fn set_hit_rects(app: &AppHandle, label: &str, rects: Vec<Rect>) {
    let st = app.state::<AppState>();
    let mut map = st.hit.lock();
    map.entry(label.to_string()).or_default().rects = rects;
}

pub fn set_passthrough(app: &AppHandle, label: &str, on: bool) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.set_ignore_cursor_events(on);
    }
    let st = app.state::<AppState>();
    st.hit.lock().entry(label.to_string()).or_default().passthrough = Some(on);
}

/// Раз в ~30 мс сверяет курсор с «живыми» областями окон и включает или выключает
/// пропуск кликов. Окно получает мышь только там, где что-то нарисовано.
/// Положение и масштаб окон кэшируются (обновляются раз в ~0,5 с), а при неподвижной
/// мыши проверка не делается вовсе — так поток почти не тратит процессор.
pub fn start_hit_test(app: AppHandle) {
    struct Geo {
        x: f64,
        y: f64,
        scale: f64,
        visible: bool,
    }
    std::thread::Builder::new()
        .name("hit-test".into())
        .spawn(move || {
            let mut geo: HashMap<String, Geo> = HashMap::new();
            let mut last_cur = (f64::NAN, f64::NAN);
            let mut last_rects_key = String::new();
            let mut yielding = false;
            // Язычок уступившего острова: курсор в самом верху экрана над островом.
            let mut strip_since: Option<std::time::Instant> = None;
            let mut peek = false;
            let mut tick: u32 = 0;
            loop {
                // В игре курсор двигается постоянно: проверяем реже, чтобы не мешать кадрам.
                let busy = app.state::<AppState>().fullscreen.lock().busy;
                std::thread::sleep(Duration::from_millis(if busy { 90 } else { 30 }));
                tick = tick.wrapping_add(1);
                let Ok(cur) = app.cursor_position() else { continue };
                let labels: Vec<(String, Vec<Rect>, Option<bool>)> = {
                    let st = app.state::<AppState>();
                    let map = st.hit.lock();
                    map.iter().map(|(k, v)| (k.clone(), v.rects.clone(), v.passthrough)).collect()
                };
                let rects_key = format!("{labels:?}");
                let refresh_geo = tick % 16 == 0 || rects_key != last_rects_key;
                if !refresh_geo && (cur.x, cur.y) == last_cur {
                    continue;
                }
                last_cur = (cur.x, cur.y);
                last_rects_key = rects_key;
                let mut changes: Vec<(String, bool)> = vec![];
                for (label, rects, current) in labels {
                    let Some(win) = app.get_webview_window(&label) else {
                        geo.remove(&label);
                        continue;
                    };
                    if refresh_geo || !geo.contains_key(&label) {
                        let (Ok(pos), Ok(scale)) = (win.inner_position(), win.scale_factor()) else { continue };
                        let visible = win.is_visible().unwrap_or(false);
                        geo.insert(label.clone(), Geo { x: pos.x as f64, y: pos.y as f64, scale, visible });
                    }
                    let g = &geo[&label];
                    if !g.visible {
                        continue;
                    }
                    let lx = (cur.x - g.x) / g.scale;
                    let ly = (cur.y - g.y) / g.scale;
                    let inside = rects.iter().any(|r| lx >= r[0] && ly >= r[1] && lx <= r[0] + r[2] && ly <= r[1] + r[3]);
                    // Остров уступает место: с зажатым Ctrl, а при развёрнутом окне — всегда, если не зажат Alt.
                    // Тогда он полупрозрачный, уезжает вверх и пропускает клики к вкладкам браузера под ним.
                    let mut inside = inside;
                    if label == "island" {
                        let near = rects.iter().any(|r| lx >= r[0] - 30.0 && ly >= r[1] - 30.0 && lx <= r[0] + r[2] + 30.0 && ly <= r[1] + r[3] + 30.0);
                        let (mode, open) = {
                            let st = app.state::<AppState>();
                            let c = st.config.read();
                            (c.get_str("island", "yield"), *st.island_open.lock())
                        };
                        let ctrl = crate::system::imp::key_down(0x11);
                        let alt = crate::system::imp::key_down(0x12);
                        let want_yield = !open
                            && (if yielding { near } else { inside })
                            && mode != "off"
                            && (ctrl || (mode == "maximized" && !alt && crate::winutil::is_maximized_foreground()));
                        if want_yield != yielding {
                            yielding = want_yield;
                            let _ = win.emit_to("island", "island://yield", yielding);
                        }
                        // Тонкая полоска в 3 px у верхнего края, только в ширину острова: задержали курсор
                        // на 150 мс — остров выглядывает язычком, по клику раскрывается с меню.
                        let top_pos = c_pos_top(&app);
                        let in_strip = top_pos
                            && rects.first().is_some_and(|r| lx >= r[0] && lx <= r[0] + r[2])
                            && cur.y - g.y >= -1.0
                            && cur.y - g.y <= 3.0;
                        strip_since = if yielding && in_strip { strip_since.or(Some(std::time::Instant::now())) } else { None };
                        let want_peek = yielding && (strip_since.is_some_and(|t| t.elapsed() >= Duration::from_millis(150)) || (peek && inside));
                        if want_peek != peek {
                            peek = want_peek;
                            let _ = win.emit_to("island", "island://peek", peek);
                        }
                        if yielding && !peek {
                            inside = false;
                        }
                    }
                    let want_pass = !inside;
                    if current != Some(want_pass) {
                        let _ = win.set_ignore_cursor_events(want_pass);
                        // Окно со сквозными кликами не получает mouseleave — сообщаем сами,
                        // чтобы подсказки и меню закрывались, когда курсор ушёл.
                        let _ = win.emit_to(label.as_str(), if want_pass { "hit://leave" } else { "hit://enter" }, ());
                        changes.push((label, want_pass));
                    }
                }
                if !changes.is_empty() {
                    let st = app.state::<AppState>();
                    let mut map = st.hit.lock();
                    for (label, pass) in changes {
                        map.entry(label).or_default().passthrough = Some(pass);
                    }
                }
            }
        })
        .expect("hit-test thread");
}

/// Остров стоит у верхнего края экрана (а не внизу и не в своём месте посреди экрана).
fn c_pos_top(app: &AppHandle) -> bool {
    let st = app.state::<AppState>();
    let c = st.config.read();
    let p = c.get_str("island", "position");
    p != "bottom" && (p != "custom" || c.get("island", "custom_y").as_f64().unwrap_or(0.0) <= 4.0)
}

// ---------------- Полноэкранные приложения и питание ----------------

pub fn start_system_watch(app: AppHandle) {
    std::thread::Builder::new()
        .name("system-watch".into())
        .spawn(move || {
            let mut last_fs = crate::system::FullscreenState::default();
            let mut tick = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(1000));
                tick += 1;
                let fs = crate::system::imp::fullscreen_state();
                if fs != last_fs {
                    last_fs = fs;
                    *app.state::<AppState>().fullscreen.lock() = fs;
                    let _ = app.emit("system://fullscreen", fs);
                    apply_island_visibility(&app);
                }
                if fs.busy && tick % 3 == 0 {
                    keep_island_on_top(&app);
                }
                if tick % 30 == 1 {
                    let p = crate::system::imp::power_state();
                    let _ = app.emit("system://power", p);
                }
            }
        })
        .expect("system-watch thread");
}

/// Перекрыто ли окно: над ним лежит видимое окно другой программы «поверх всех»,
/// или у нашего окна сбросился флаг «поверх всех».
#[cfg(windows)]
fn covered_by_topmost(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindow, GetWindowLongW, GetWindowRect, IsWindowVisible, GWL_EXSTYLE, GW_HWNDPREV, WS_EX_TOPMOST};
    unsafe {
        let mut me = RECT::default();
        let _ = GetWindowRect(hwnd, &mut me);
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0 {
            return true;
        }
        let own = std::process::id();
        let mut cur = hwnd;
        for _ in 0..64 {
            let Ok(prev) = GetWindow(cur, GW_HWNDPREV) else { return false };
            if prev.0.is_null() {
                return false;
            }
            cur = prev;
            if IsWindowVisible(cur).as_bool()
                && GetWindowLongW(cur, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
                && crate::system::imp::window_pid(cur.0 as isize) != own
            {
                let mut r = RECT::default();
                if GetWindowRect(cur, &mut r).is_ok() && r.left < me.right && r.right > me.left && r.top < me.bottom && r.bottom > me.top {
                    return true;
                }
            }
        }
        false
    }
}

/// Игры в оконном и «безрамочном» режиме сами встают поверх всех окон, поэтому
/// раз в секунду возвращаем остров наверх. В эксклюзивном полноэкранном режиме
/// игра рисует мимо рабочего стола, и никакое окно поверх неё не видно.
fn keep_island_on_top(app: &AppHandle) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOOWNERZORDER};
        for label in ["island", "mascot"] {
            let Some(w) = app.get_webview_window(label) else { continue };
            if !w.is_visible().unwrap_or(false) {
                continue;
            }
            if let Ok(h) = w.hwnd() {
                let hwnd = HWND(h.0 as *mut _);
                // Поднимаем окно, только если его кто-то перекрыл: лишний SetWindowPos заставляет
                // Windows пересобирать кадр поверх игры.
                if covered_by_topmost(hwnd) {
                    unsafe {
                        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

/// Прячет остров в полноэкранных приложениях согласно настройке «Когда прятаться».
pub fn apply_island_visibility(app: &AppHandle) {
    let st = app.state::<AppState>();
    let fs = *st.fullscreen.lock();
    let (enabled, mode) = {
        let cfg = st.config.read();
        (cfg.get_bool("island", "enabled"), cfg.get_str("island", "hide_mode"))
    };
    let Some(win) = app.get_webview_window("island") else { return };
    let hide = !enabled
        || st.island_user_hidden.load(Ordering::SeqCst)
        || match mode.as_str() {
            "fullscreen" => fs.busy,
            "games" => fs.game,
            _ => false,
        };
    let visible = win.is_visible().unwrap_or(false);
    if hide && visible {
        let _ = win.hide();
    } else if !hide && !visible {
        let _ = win.show();
    }
}
