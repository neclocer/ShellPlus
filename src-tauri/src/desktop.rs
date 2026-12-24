//! Модули рабочего стола: док, виджеты (этап 3), обои (этап 5), маскот (этап 6).
//! Каждый включается в настройках; выключенный модуль не создаёт окна и не тратит ресурсы.

use crate::{windows_mgr, winutil, AppState};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// Окно дока выше самой полосы: сверху остаётся место для меню и подсказок,
/// а пустая часть пропускает клики насквозь.
pub const DOCK_H: f64 = 420.0;

#[derive(Default)]
pub struct DesktopState {
    /// Состояние автоскрытия панели задач до нас (чтобы вернуть при выходе).
    pub taskbar_prev: parking_lot::Mutex<Option<bool>>,
    pub stats_on: AtomicBool,
    pub dock_watch_on: AtomicBool,
}

const LABELS: &[&str] = &["dock", "widgets", "wallpaper", "mascot"];

pub fn is_desktop_window(label: &str) -> bool {
    LABELS.contains(&label)
}

pub fn on_ready(app: &AppHandle, win: &WebviewWindow) {
    match win.label() {
        "dock" => position_dock(app),
        "widgets" => position_widgets(app),
        _ => {}
    }
    let _ = win.show();
    crate::wallpaper::after_show(app, win);
}

pub fn start(app: &AppHandle) {
    for s in ["dock", "widgets", "wallpaper", "mascot"] {
        apply(app, s);
    }
}

pub fn shutdown(app: &AppHandle) {
    restore_taskbar(app);
    crate::wallpaper::shutdown(app);
}

fn enabled(app: &AppHandle, section: &str) -> bool {
    app.state::<AppState>().config.read().get_bool(section, "enabled")
}

fn overlay(app: &AppHandle, label: &str, w: f64, h: f64) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title("ShellPlus")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        // Док, как панель задач, не забирает фокус у окна, в котором работаешь.
        .focusable(label != "dock")
        .inner_size(w, h)
        .build()
}

pub fn apply(app: &AppHandle, section: &str) {
    match section {
        "dock" => {
            let on = enabled(app, "dock");
            if on {
                if app.get_webview_window("dock").is_none() {
                    match overlay(app, "dock", 1200.0, DOCK_H) {
                        Ok(w) => {
                            let _ = w.set_always_on_top(true);
                            windows_mgr::set_passthrough(app, "dock", true);
                        }
                        Err(e) => tracing::warn!("док: {e}"),
                    }
                }
                position_dock(app);
                start_dock_watch(app);
            } else if let Some(w) = app.get_webview_window("dock") {
                let _ = w.destroy();
            }
            sync_taskbar(app);
        }
        "widgets" => {
            let on = enabled(app, "widgets");
            if on {
                if app.get_webview_window("widgets").is_none() {
                    match overlay(app, "widgets", 800.0, 600.0) {
                        Ok(w) => {
                            let _ = w.set_always_on_bottom(true);
                            windows_mgr::set_passthrough(app, "widgets", true);
                        }
                        Err(e) => tracing::warn!("виджеты: {e}"),
                    }
                }
                position_widgets(app);
                start_stats(app);
            } else {
                app.state::<AppState>().ext.desktop.stats_on.store(false, Ordering::SeqCst);
                if let Some(w) = app.get_webview_window("widgets") {
                    let _ = w.destroy();
                }
            }
        }
        "wallpaper" => crate::wallpaper::apply(app),
        "mascot" => crate::mascot::apply(app),
        "servers" => {}
        _ => {}
    }
}

pub fn position_dock(app: &AppHandle) {
    let Some(win) = app.get_webview_window("dock") else { return };
    let Some(mon) = windows_mgr::monitor_by_index(app, 0) else { return };
    let s = mon.scale_factor();
    let wa = mon.work_area();
    let w = wa.size.width as f64 / s;
    let _ = win.set_size(LogicalSize::new(w, DOCK_H));
    let y = wa.position.y as f64 + wa.size.height as f64 - DOCK_H * s;
    let _ = win.set_position(PhysicalPosition::new(wa.position.x, y.round() as i32));
}

pub fn position_widgets(app: &AppHandle) {
    let Some(win) = app.get_webview_window("widgets") else { return };
    let Some(mon) = windows_mgr::monitor_by_index(app, 0) else { return };
    let s = mon.scale_factor();
    let wa = mon.work_area();
    let _ = win.set_size(LogicalSize::new(wa.size.width as f64 / s, wa.size.height as f64 / s));
    let _ = win.set_position(PhysicalPosition::new(wa.position.x, wa.position.y));
}

// ---------------- Панель задач ----------------

fn sync_taskbar(app: &AppHandle) {
    let want = {
        let st = app.state::<AppState>();
        let c = st.config.read();
        c.get_bool("dock", "enabled") && c.get_bool("dock", "hide_taskbar")
    };
    let st = app.state::<AppState>();
    let mut prev = st.ext.desktop.taskbar_prev.lock();
    if want && prev.is_none() {
        let was = winutil::taskbar_hide();
        *prev = Some(was);
        // Отметка на диске: если программа упадёт, при следующем запуске панель вернётся.
        let _ = std::fs::write(taskbar_marker(), if was { "1" } else { "0" });
        tracing::info!("панель задач спрятана (автоскрытие было: {was})");
        // Рабочая область меняется не сразу.
        let a = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(800));
            position_dock(&a);
            position_widgets(&a);
        });
    } else if !want {
        if let Some(was) = prev.take() {
            winutil::taskbar_show(was);
            let _ = std::fs::remove_file(taskbar_marker());
            tracing::info!("панель задач возвращена");
        }
        drop(prev);
        mm_restore();
        return;
    }
    drop(prev);
    // Галочку «на всех дисплеях» можно переключить и при уже спрятанной панели.
    if want {
        let mm_off = app.state::<AppState>().config.read().get("dock", "mm_off").as_bool().unwrap_or(true);
        if mm_off {
            mm_disable();
        } else {
            mm_restore();
        }
    }
}

// ------- «Показывать панель задач на всех дисплеях» -------

/// Нужно перезапустить Проводник, чтобы он перестал показывать вторую панель.
pub static MM_NEEDS_RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn mm_marker() -> std::path::PathBuf {
    crate::config::data_dir().join("mmtaskbar-prev")
}

/// При двух и более мониторах выключаем в Windows панель на всех дисплеях; прежнее значение — в файле.
fn mm_disable() {
    if winutil::monitor_count() < 2 || mm_marker().exists() {
        return;
    }
    let old = winutil::mm_taskbar_get();
    if old == Some(0) {
        return;
    }
    let _ = std::fs::write(mm_marker(), old.map(|v| v.to_string()).unwrap_or_else(|| "нет".into()));
    let ok = winutil::mm_taskbar_set(Some(0));
    tracing::info!("«панель на всех дисплеях»: было {old:?}, ставлю 0 — {}", if ok { "готово" } else { "не вышло" });
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(3));
        let still = winutil::has_secondary_taskbar();
        MM_NEEDS_RESTART.store(still, Ordering::SeqCst);
        tracing::info!("«панель на всех дисплеях»: вторая панель после смены настройки {}", if still { "осталась — нужен перезапуск Проводника" } else { "пропала" });
    });
}

/// Возвращаем прежнее значение (выключение опции, выход, восстановление после сбоя).
pub fn mm_restore() {
    let Ok(v) = std::fs::read_to_string(mm_marker()) else { return };
    let old = v.trim().parse::<u32>().ok();
    let ok = winutil::mm_taskbar_set(old);
    let _ = std::fs::remove_file(mm_marker());
    MM_NEEDS_RESTART.store(false, Ordering::SeqCst);
    tracing::info!("«панель на всех дисплеях»: возвращаю {old:?} — {}", if ok { "готово" } else { "не вышло" });
}

#[derive(serde::Serialize)]
pub struct MmStatus {
    monitors: i32,
    changed: bool,
    needs_restart: bool,
}

#[tauri::command]
pub async fn taskbar_mm_status() -> MmStatus {
    MmStatus {
        monitors: winutil::monitor_count(),
        changed: mm_marker().exists(),
        needs_restart: MM_NEEDS_RESTART.load(Ordering::SeqCst) && winutil::has_secondary_taskbar(),
    }
}

/// Перезапуск Проводника по кнопке в настройках. Обои живут внутри окна рабочего стола Проводника,
/// поэтому перед этим их отцепляем, а потом ставим заново.
#[tauri::command]
pub async fn restart_explorer(app: AppHandle) {
    tracing::info!("перезапуск Проводника по кнопке");
    crate::wallpaper::shutdown(&app);
    tauri::async_runtime::spawn_blocking(winutil::restart_explorer).await.ok();
    tokio::time::sleep(Duration::from_secs(3)).await;
    MM_NEEDS_RESTART.store(winutil::has_secondary_taskbar(), Ordering::SeqCst);
    winutil::reassert_taskbar_hidden();
    crate::wallpaper::apply(&app);
}

fn taskbar_marker() -> std::path::PathBuf {
    crate::config::data_dir().join("taskbar-hidden")
}

/// Если в прошлый раз программа завершилась, не вернув панель задач (сбой, снятие задачи), — возвращаем.
pub fn restore_taskbar_after_crash() {
    let m = taskbar_marker();
    if let Ok(v) = std::fs::read_to_string(&m) {
        tracing::warn!("в прошлый раз панель задач осталась спрятанной — возвращаю");
        winutil::taskbar_show(v.trim() == "1");
        let _ = std::fs::remove_file(&m);
    }
    mm_restore();
}

pub fn restore_taskbar(app: &AppHandle) {
    let st = app.state::<AppState>();
    if let Some(was) = st.ext.desktop.taskbar_prev.lock().take() {
        winutil::taskbar_show(was);
        let _ = std::fs::remove_file(taskbar_marker());
        tracing::info!("панель задач возвращена при выходе");
    }
    mm_restore();
}

// ---------------- Док: «прячется, когда окно касается дока» ----------------

fn start_dock_watch(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.ext.desktop.dock_watch_on.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("dock-watch".into())
        .spawn(move || {
            let mut last: Option<bool> = None;
            let mut tick = 0u32;
            let mut edge_ticks = 0u32;
            let mut geo: Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> = None;
            loop {
                std::thread::sleep(Duration::from_millis(125));
                tick = tick.wrapping_add(1);
                // Курсор у нижнего края экрана дока — показываем док поверх любых окон
                // (после короткой задержки, чтобы не выезжал случайно; в играх — нет).
                if tick % 8 == 1 || geo.is_none() {
                    geo = app.get_webview_window("dock").and_then(|w| Some((w.outer_position().ok()?, w.inner_size().ok()?)));
                }
                if let (Some((pos, size)), Ok(cur)) = (geo, app.cursor_position()) {
                    {
                        let bottom = (pos.y + size.height as i32) as f64;
                        let inside_x = cur.x >= pos.x as f64 && cur.x <= (pos.x + size.width as i32) as f64;
                        let at_edge = inside_x && cur.y >= bottom - 3.0 && cur.y <= bottom + 1.0;
                        let busy = app.state::<AppState>().fullscreen.lock().busy;
                        edge_ticks = if at_edge && !busy { edge_ticks + 1 } else { 0 };
                        if edge_ticks == 2 {
                            let _ = app.emit_to("dock", "dock://reveal", ());
                        }
                    }
                }
                // Следим за панелями задач каждые 125 мс: каждое их изменение — в лог.
                if app.state::<AppState>().ext.desktop.taskbar_prev.lock().is_some() {
                    winutil::watch_secondary();
                }
                // Прятать по событию показа умеет отдельный поток; здесь — запасная проверка раз в 2 с
                // (например, после перезапуска Проводника) и конец «подглядывания» в трей.
                if tick % 4 != 0 {
                    continue;
                }
                if app.state::<AppState>().ext.desktop.taskbar_prev.lock().is_some() && (tick % 16 == 0 || winutil::peeking()) {
                    winutil::reassert_taskbar_hidden();
                }
                let Some(win) = app.get_webview_window("dock") else {
                    app.state::<AppState>().ext.desktop.dock_watch_on.store(false, Ordering::SeqCst);
                    return;
                };
                let (Ok(pos), Ok(size), Ok(s)) = (win.outer_position(), win.inner_size(), win.scale_factor()) else { continue };
                // Полоса самого дока — нижние ~110 px окна.
                let bar_top = pos.y + size.height as i32 - (110.0 * s) as i32;
                let covered = winutil::foreground_rect()
                    .map(|r| r.bottom > bar_top && r.top < pos.y + size.height as i32 && r.right > pos.x && r.left < pos.x + size.width as i32)
                    .unwrap_or(false);
                if last != Some(covered) {
                    last = Some(covered);
                    let _ = app.emit_to("dock", "dock://covered", covered);
                }
            }
        })
        .ok();
}

// ---------------- Загрузка системы для виджетов ----------------

fn start_stats(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.ext.desktop.stats_on.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("stats".into())
        .spawn(move || {
            use sysinfo::{Networks, System};
            let (Ok(mut sys), Ok(mut nets)) = (System::new(), Networks::new_with_refreshed_list()) else {
                tracing::warn!("sysinfo недоступен");
                return;
            };
            let mut last = std::time::Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(2));
                if !app.state::<AppState>().ext.desktop.stats_on.load(Ordering::SeqCst) {
                    return;
                }
                sys.refresh_cpu_usage();
                sys.refresh_memory();
                nets.refresh(true);
                let secs = last.elapsed().as_secs_f64().max(0.5);
                last = std::time::Instant::now();
                let (rx, tx) = nets.iter().fold((0u64, 0u64), |a, (_, n)| (a.0 + n.received(), a.1 + n.transmitted()));
                let _ = app.emit(
                    "sys://stats",
                    json!({
                        "cpu": sys.global_cpu_usage(),
                        "mem_used": sys.used_memory(),
                        "mem_total": sys.total_memory(),
                        "rx": (rx as f64 / secs) as u64,
                        "tx": (tx as f64 / secs) as u64,
                    }),
                );
            }
        })
        .ok();
}

// ---------------- Команды дока ----------------

#[tauri::command]
pub async fn dock_windows() -> Vec<winutil::WinInfo> {
    winutil::list_windows()
}

#[tauri::command]
pub async fn window_activate(hwnd: isize) {
    winutil::activate(hwnd);
}

#[tauri::command]
pub async fn window_close(hwnd: isize) {
    winutil::close_window(hwnd);
}

#[tauri::command]
pub async fn app_icon(path: String, hwnd: Option<isize>, aumid: Option<String>) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || winutil::app_icon_data_url(&path, hwnd, aumid.as_deref())).await.ok().flatten()
}

/// Открыть файлы в программе (файл перетащили на иконку в доке).
#[tauri::command]
pub async fn open_with(app_path: String, files: Vec<String>) -> Result<(), String> {
    let args = files.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(" ");
    crate::system::imp::shell_execute(&app_path, &args, "open", "", true)
}

#[tauri::command]
pub async fn special_folder(app: AppHandle, kind: String) -> Result<(), String> {
    match kind.as_str() {
        "downloads" => {
            let p = dirs::download_dir().ok_or("Папка «Загрузки» не найдена")?;
            if app.state::<AppState>().config.read().get_bool("general", "own_explorer") {
                return crate::windows_mgr::open_tool(&app, "explorer", &p.display().to_string()).map_err(|e| e.to_string());
            }
            crate::system::imp::shell_execute(&p.display().to_string(), "", "open", "", true)
        }
        "trash" => crate::system::imp::shell_execute("explorer.exe", "shell:RecycleBinFolder", "open", "", true),
        _ => Err("Неизвестная папка".into()),
    }
}

/// Список недавно запущенных программ для подсказок (exe активных окон).
#[tauri::command]
pub async fn running_apps() -> Vec<String> {
    let mut v: Vec<String> = winutil::list_windows().into_iter().map(|w| w.exe).filter(|e| !e.is_empty()).collect();
    v.sort();
    v.dedup();
    v
}
