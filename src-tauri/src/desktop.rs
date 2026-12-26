
use crate::{windows_mgr, winutil, AppState};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const DOCK_H: f64 = 420.0;

#[derive(Default)]
pub struct DesktopState {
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
        let _ = std::fs::write(taskbar_marker(), if was { "1" } else { "0" });
        tracing::info!("панель задач спрятана (автоскрытие было: {was})");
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
    if want {
        let mm_off = app.state::<AppState>().config.read().get("dock", "mm_off").as_bool().unwrap_or(true);
        if mm_off {
            mm_disable();
        } else {
            mm_restore();
        }
    }
}

pub static MM_NEEDS_RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn mm_marker() -> std::path::PathBuf {
    crate::config::data_dir().join("mmtaskbar-prev")
}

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
                if app.state::<AppState>().ext.desktop.taskbar_prev.lock().is_some() {
                    winutil::watch_secondary();
                }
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

static STATS_SUBS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static STATS_RUNNING: AtomicBool = AtomicBool::new(false);

fn stats_wanted(app: &AppHandle) -> bool {
    app.state::<AppState>().ext.desktop.stats_on.load(Ordering::SeqCst) || STATS_SUBS.load(Ordering::SeqCst) > 0
}

#[tauri::command]
pub async fn stats_listen(app: AppHandle, on: bool) {
    if on {
        STATS_SUBS.fetch_add(1, Ordering::SeqCst);
        ensure_stats(&app);
    } else if STATS_SUBS.fetch_sub(1, Ordering::SeqCst) <= 0 {
        STATS_SUBS.store(0, Ordering::SeqCst);
    }
}

fn start_stats(app: &AppHandle) {
    app.state::<AppState>().ext.desktop.stats_on.store(true, Ordering::SeqCst);
    ensure_stats(app);
}

fn ensure_stats(app: &AppHandle) {
    if STATS_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("stats".into())
        .spawn(move || {
            use sysinfo::{Networks, System};
            let (Ok(mut sys), Ok(mut nets)) = (System::new(), Networks::new_with_refreshed_list()) else {
                tracing::warn!("sysinfo недоступен");
                STATS_RUNNING.store(false, Ordering::SeqCst);
                return;
            };
            let mut last = std::time::Instant::now();
            let mut gpu = crate::gpu::Gpu::new();
            let mut disks = sysinfo::Disks::new_with_refreshed_list().ok();
            let mut tick = 0u32;
            let mut disk_json = serde_json::Value::Null;
            loop {
                std::thread::sleep(Duration::from_secs(2));
                if !stats_wanted(&app) {
                    STATS_RUNNING.store(false, Ordering::SeqCst);
                    return;
                }
                sys.refresh_cpu_usage();
                sys.refresh_memory();
                nets.refresh(true);
                let secs = last.elapsed().as_secs_f64().max(0.5);
                last = std::time::Instant::now();
                let (rx, tx) = nets.iter().fold((0u64, 0u64), |a, (_, n)| (a.0 + n.received(), a.1 + n.transmitted()));
                let gpu_load = gpu.as_mut().and_then(|g| g.sample());
                if tick % 15 == 0 {
                    if let Some(d) = disks.as_mut() {
                        d.refresh(true);
                        disk_json = json!(d
                            .iter()
                            .filter(|x| x.total_space() > 1_000_000_000)
                            .map(|x| json!({"name": x.mount_point().display().to_string(), "total": x.total_space(), "free": x.available_space()}))
                            .collect::<Vec<_>>());
                    }
                }
                tick = tick.wrapping_add(1);
                let p = crate::system::imp::power_state();
                let _ = app.emit(
                    "sys://stats",
                    json!({
                        "cpu": sys.global_cpu_usage(),
                        "mem_used": sys.used_memory(),
                        "mem_total": sys.total_memory(),
                        "rx": (rx as f64 / secs) as u64,
                        "tx": (tx as f64 / secs) as u64,
                        "gpu": gpu_load,
                        "cores": sys.cpus().len(),
                        "disks": disk_json,
                        "battery": p.battery_percent,
                        "on_battery": p.on_battery,
                        "uptime": System::uptime().unwrap_or(0),
                    }),
                );
            }
        })
        .ok();
}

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

#[tauri::command]
pub async fn running_apps() -> Vec<String> {
    let mut v: Vec<String> = winutil::list_windows().into_iter().map(|w| w.exe).filter(|e| !e.is_empty()).collect();
    v.sort();
    v.dedup();
    v
}

static THUMBS: parking_lot::Mutex<Option<std::collections::HashMap<isize, (std::time::Instant, String)>>> = parking_lot::Mutex::new(None);

pub fn encode_thumb(img: &image::RgbaImage, max_w: u32) -> Option<String> {
    use base64::Engine;
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    let max_w = max_w.clamp(80, 640);
    let (w, h) = if img.width() > max_w { (max_w, (img.height() as f64 * max_w as f64 / img.width() as f64).max(1.0) as u32) } else { (img.width(), img.height()) };
    let small = image::imageops::thumbnail(img, w, h);
    let rgb = image::DynamicImage::ImageRgba8(small).to_rgb8();
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 72);
    enc.encode_image(&rgb).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(buf.into_inner())))
}

#[tauri::command]
pub async fn window_thumb(hwnd: isize, max_w: Option<u32>) -> Option<String> {
    let max_w = max_w.unwrap_or(260);
    {
        let g = THUMBS.lock();
        if let Some((t, s)) = g.as_ref().and_then(|m| m.get(&hwnd)) {
            if t.elapsed() < Duration::from_millis(1500) {
                return Some(s.clone());
            }
        }
    }
    let res = tauri::async_runtime::spawn_blocking(move || {
        let win = xcap::Window::all().ok()?.into_iter().find(|w| w.id().ok().map(|id| id as isize) == Some(hwnd))?;
        if win.is_minimized().unwrap_or(false) {
            return None;
        }
        let img = win.capture_image().ok()?;
        encode_thumb(&img, max_w)
    })
    .await
    .ok()
    .flatten();
    if let Some(s) = &res {
        let mut g = THUMBS.lock();
        let m = g.get_or_insert_with(Default::default);
        if m.len() > 64 {
            m.clear();
        }
        m.insert(hwnd, (std::time::Instant::now(), s.clone()));
    }
    res
}

#[derive(serde::Serialize, Default)]
pub struct MemUsage {
    pub total: u64,
    pub main: u64,
    pub webview: u64,
    pub processes: usize,
}

pub fn own_memory() -> MemUsage {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let Ok(mut sys) = System::new() else { return MemUsage::default() };
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_memory());
    let me = sysinfo::Pid::from_u32(std::process::id());
    let mut ours = std::collections::HashSet::new();
    ours.insert(me);
    loop {
        let before = ours.len();
        for (pid, p) in sys.processes() {
            if let Some(parent) = p.parent() {
                if ours.contains(&parent) {
                    ours.insert(*pid);
                }
            }
        }
        if ours.len() == before {
            break;
        }
    }
    let mut out = MemUsage::default();
    for pid in &ours {
        if let Some(p) = sys.process(*pid) {
            let m = p.memory();
            out.total += m;
            if *pid == me {
                out.main = m;
            } else {
                out.webview += m;
            }
        }
    }
    out.processes = ours.len();
    out
}

#[tauri::command]
pub async fn mem_usage() -> MemUsage {
    tauri::async_runtime::spawn_blocking(own_memory).await.unwrap_or_default()
}

#[cfg(test)]
mod thumb_tests {
    #[test]
    fn thumb_encodes_small_jpeg() {
        let img = image::RgbaImage::from_pixel(800, 600, image::Rgba([10, 200, 30, 255]));
        let s = super::encode_thumb(&img, 200).unwrap();
        assert!(s.starts_with("data:image/jpeg;base64,"));
        assert!(s.len() < 20_000);
    }

    #[test]
    fn own_memory_counts_self() {
        let m = super::own_memory();
        assert!(m.processes >= 1);
        assert!(m.main > 0);
    }
}
