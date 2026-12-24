//! Живые и видеообои: окно встраивается за иконки рабочего стола (приём с WorkerW).
//! Видео декодирует видеокарта (через WebView2), а ядро ставит обои на паузу,
//! когда поверх игра или полноэкранное окно, когда стол закрыт окном, и на батарее.

use crate::{windows_mgr, AppState};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

static WATCH_ON: AtomicBool = AtomicBool::new(false);
static ATTACHED: AtomicBool = AtomicBool::new(false);
/// Окно обоев закрываем мы сами (выключили обои, выход) — тогда пересоздавать не надо.
static CLOSING: AtomicBool = AtomicBool::new(false);
static RECREATED: parking_lot::Mutex<Vec<std::time::Instant>> = parking_lot::Mutex::new(Vec::new());

/// Окно обоев закрылось не по нашей воле (обычно Проводник пересоздал окно рабочего стола,
/// в которое мы встроились). Если обои включены — ставим заново, но не чаще 3 раз в минуту.
pub fn on_destroyed(app: &AppHandle) {
    ATTACHED.store(false, Ordering::SeqCst);
    if CLOSING.swap(false, Ordering::SeqCst) || !enabled(app) {
        return;
    }
    let mut r = RECREATED.lock();
    r.retain(|t| t.elapsed() < Duration::from_secs(60));
    if r.len() >= 3 {
        tracing::warn!("обои: окно закрывается снова и снова — больше не пересоздаю (пришли лог)");
        return;
    }
    r.push(std::time::Instant::now());
    drop(r);
    tracing::warn!("обои: окно закрылось не по нашей воле — ставлю заново");
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let a2 = a.clone();
        let _ = a.run_on_main_thread(move || apply(&a2));
    });
}

fn enabled(app: &AppHandle) -> bool {
    app.state::<AppState>().config.read().get_bool("wallpaper", "enabled")
}

pub fn apply(app: &AppHandle) {
    let (scene_audio,) = {
        let st = app.state::<AppState>();
        let c = st.config.read();
        (c.get_bool("wallpaper", "enabled") && c.get_str("wallpaper", "kind") == "scene" && c.get_bool("wallpaper", "react_to_music"),)
    };
    crate::audio::set_active(app, scene_audio);
    if enabled(app) {
        {
            let st = app.state::<AppState>();
            let c = st.config.read();
            let path = c.get_str("wallpaper", "path");
            let exists = !path.is_empty() && std::path::Path::new(path.trim_matches('"')).exists();
            tracing::info!("обои: включены, вид «{}», файл «{path}» ({})", c.get_str("wallpaper", "kind"), if path.is_empty() { "не выбран" } else if exists { "есть" } else { "не найден" });
        }
        if app.get_webview_window("wallpaper").is_none() {
            let res = WebviewWindowBuilder::new(app, "wallpaper", WebviewUrl::App("index.html".into()))
                .title("ShellPlus — обои")
                .decorations(false)
                .shadow(false)
                .resizable(false)
                .skip_taskbar(true)
                .focusable(false)
                .visible(false)
                .always_on_bottom(true)
                .build();
            match res {
                Ok(w) => {
                    let _ = w.set_ignore_cursor_events(true);
                    fit(app, &w);
                }
                Err(e) => tracing::warn!("обои: {e}"),
            }
        }
        start_watch(app);
    } else if let Some(w) = app.get_webview_window("wallpaper") {
        CLOSING.store(true, Ordering::SeqCst);
        detach(&w);
        let _ = w.destroy();
        refresh_desktop();
    }
}

fn fit(app: &AppHandle, w: &WebviewWindow) {
    if let Some(m) = windows_mgr::monitor_by_index(app, 0) {
        let _ = w.set_position(PhysicalPosition::new(m.position().x, m.position().y));
        let _ = w.set_size(PhysicalSize::new(m.size().width, m.size().height));
    }
}

/// Окно показано — встраиваем его за иконки.
pub fn after_show(app: &AppHandle, win: &WebviewWindow) {
    if win.label() != "wallpaper" {
        return;
    }
    fit(app, win);
    attach(app, win);
}

pub fn shutdown(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("wallpaper") {
        CLOSING.store(true, Ordering::SeqCst);
        detach(&w);
        let _ = w.destroy();
        refresh_desktop();
    }
}

#[cfg(windows)]
fn attach(app: &AppHandle, win: &WebviewWindow) {
    use windows::core::{BOOL, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let Ok(h) = win.hwnd() else { return };
    let ours = HWND(h.0 as *mut _);
    unsafe extern "system" fn find(top: HWND, lp: LPARAM) -> BOOL {
        unsafe {
            let shell = windows::core::w!("SHELLDLL_DefView");
            if let Ok(dv) = FindWindowExW(Some(top), None, shell, PCWSTR::null()) {
                if !dv.0.is_null() {
                    let worker = FindWindowExW(None, Some(top), windows::core::w!("WorkerW"), PCWSTR::null()).unwrap_or_default();
                    *(lp.0 as *mut HWND) = worker;
                }
            }
        }
        BOOL(1)
    }
    unsafe {
        let Ok(progman) = FindWindowW(windows::core::w!("Progman"), PCWSTR::null()) else { return };
        // Просим Проводник создать WorkerW за иконками.
        let mut r = 0usize;
        let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0xD), LPARAM(0x1), SMTO_NORMAL, 1000, Some(&mut r));
        let _ = SendMessageTimeoutW(progman, 0x052C, WPARAM(0), LPARAM(0), SMTO_NORMAL, 1000, Some(&mut r));
        // Windows 11 24H2: WorkerW живёт внутри Progman, рядом с окном иконок.
        let mut worker = FindWindowExW(Some(progman), None, windows::core::w!("WorkerW"), PCWSTR::null()).unwrap_or_default();
        let inside = !worker.0.is_null();
        if !inside {
            // Классическая схема: WorkerW сразу за окном, в котором лежат иконки.
            let _ = EnumWindows(Some(find), LPARAM(&mut worker as *mut _ as isize));
        }
        let build = windows_build();
        let dv = FindWindowExW(Some(progman), None, windows::core::w!("SHELLDLL_DefView"), PCWSTR::null()).unwrap_or_default();
        // Windows 11 24H2: окно иконок и WorkerW живут прямо в Progman, а сам Progman рисуется композитором.
        // Тогда обои — дочернее окно Progman между иконками и WorkerW, и обязательно «слоистое»
        // (WS_EX_LAYERED), иначе композитор его не показывает.
        let new_scheme = inside && !dv.0.is_null();
        let parent = if new_scheme { progman } else if worker.0.is_null() { progman } else { worker };
        tracing::info!(
            "обои: Windows сборка {build}, встраиваю за иконки ({})",
            if new_scheme { "24H2: в Progman между иконками и WorkerW" } else if worker.0.is_null() { "в Progman" } else { "классический WorkerW" }
        );
        if new_scheme {
            let ex = GetWindowLongPtrW(ours, GWL_EXSTYLE);
            SetWindowLongPtrW(ours, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
            let _ = SetLayeredWindowAttributes(ours, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
        }
        if SetParent(ours, Some(parent)).is_ok() {
            ATTACHED.store(true, Ordering::SeqCst);
            if let Some(m) = windows_mgr::monitor_by_index(app, 0) {
                // Координаты относительно родителя (виртуального экрана).
                let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
                // В новой схеме ставим сразу под окном иконок, в старой — в самый низ WorkerW.
                let after = if new_scheme { dv } else { HWND_BOTTOM };
                let _ = SetWindowPos(
                    ours,
                    Some(after),
                    m.position().x - vx,
                    m.position().y - vy,
                    m.size().width as i32,
                    m.size().height as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if new_scheme {
                // WorkerW (обычные обои Windows) — под нашим окном.
                let _ = SetWindowPos(worker, Some(ours), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            } else if !dv.0.is_null() {
                // Иконки рабочего стола должны остаться поверх обоев.
                let _ = SetWindowPos(dv, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            let mut r = windows::Win32::Foundation::RECT::default();
            let _ = GetWindowRect(ours, &mut r);
            tracing::info!(
                "обои: встроены, родитель {:?}, видно={}, место {},{} {}x{}",
                GetParent(ours).unwrap_or_default().0,
                IsWindowVisible(ours).as_bool(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top
            );
        } else {
            tracing::warn!("обои: не удалось встроить окно за иконки");
        }
    }
}

/// Номер сборки Windows (26100 и выше — 24H2).
#[cfg(windows)]
fn windows_build() -> String {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut buf = [0u16; 32];
    let mut n = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            &HSTRING::from("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut n),
        )
    };
    if r.0 != 0 {
        return "?".into();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(not(windows))]
fn attach(_app: &AppHandle, _win: &WebviewWindow) {}

#[cfg(windows)]
fn detach(win: &WebviewWindow) {
    if !ATTACHED.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Ok(h) = win.hwnd() {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetParent(windows::Win32::Foundation::HWND(h.0 as *mut _), None);
        }
    }
}

#[cfg(not(windows))]
fn detach(_win: &WebviewWindow) {}

/// Перерисовать обычные обои Windows (чтобы не остался последний кадр видео).
#[cfg(windows)]
fn refresh_desktop() {
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let mut buf = [0u16; 520];
        if SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr() as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)).is_ok() {
            let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(buf.as_mut_ptr() as *mut _), SPIF_SENDCHANGE);
        }
    }
}

#[cfg(not(windows))]
fn refresh_desktop() {}

/// Правила экономии: пауза в играх и полноэкранных приложениях, когда стол закрыт,
/// и на батарее. Плюс положение мыши для интерактивных обоев.
fn start_watch(app: &AppHandle) {
    if WATCH_ON.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("wallpaper-watch".into())
        .spawn(move || {
            let mut last_pause: Option<bool> = None;
            let mut last_cur = (0.0f64, 0.0f64);
            let mut tick = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(100));
                tick += 1;
                if app.get_webview_window("wallpaper").is_none() {
                    WATCH_ON.store(false, Ordering::SeqCst);
                    return;
                }
                if tick % 10 == 0 {
                    let (pf, pc, pb) = {
                        let st = app.state::<AppState>();
                        let c = st.config.read();
                        (c.get_bool("wallpaper", "pause_fullscreen"), c.get_bool("wallpaper", "pause_covered"), c.get_bool("wallpaper", "pause_battery"))
                    };
                    let fs = *app.state::<AppState>().fullscreen.lock();
                    let power = crate::system::imp::power_state();
                    let covered = pc && crate::winutil::is_maximized_foreground();
                    let pause = (pf && fs.busy) || covered || (pb && (power.on_battery || power.saver));
                    if last_pause != Some(pause) {
                        last_pause = Some(pause);
                        let _ = app.emit_to("wallpaper", "wallpaper://pause", json!({"pause": pause, "fullscreen": fs.busy, "covered": covered, "battery": power.on_battery}));
                    }
                }
                // Мышь для интерактивных обоев — только когда обои не на паузе и мышь двигалась.
                if last_pause == Some(false) {
                    if let Ok(c) = app.cursor_position() {
                        if (c.x, c.y) != last_cur {
                            last_cur = (c.x, c.y);
                            let _ = app.emit_to("wallpaper", "wallpaper://mouse", json!({"x": c.x, "y": c.y}));
                        }
                    }
                }
            }
        })
        .ok();
}
