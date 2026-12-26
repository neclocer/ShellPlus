use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use tauri::{AppHandle, Emitter, Manager};

static TX: OnceLock<Sender<(i32, i32, i32)>> = OnceLock::new();

pub fn start(app: &AppHandle) {
    #[cfg(windows)]
    {
        let (tx, rx) = channel::<(i32, i32, i32)>();
        if TX.set(tx).is_err() {
            return;
        }
        let app2 = app.clone();
        std::thread::Builder::new()
            .name("wheel-volume".into())
            .spawn(move || {
                let mut last_hint = String::new();
                let mut last_at = std::time::Instant::now() - std::time::Duration::from_secs(10);
                while let Ok((x, y, d)) = rx.recv() {
                    if !app2.state::<crate::AppState>().config.read().get("general", "wheel_volume").as_bool().unwrap_or(true) {
                        continue;
                    }
                    let hint = if last_at.elapsed() < std::time::Duration::from_millis(600) { last_hint.clone() } else { imp::taskbar_button_name(x, y).unwrap_or_default() };
                    if hint.is_empty() {
                        continue;
                    }
                    last_hint = hint.clone();
                    last_at = std::time::Instant::now();
                    let step = if d > 0 { 0.05 } else { -0.05 };
                    if let Some((name, v)) = crate::control::step_app(&hint, step) {
                        let _ = app2.emit_to("island", "island://osd", serde_json::json!({"title": name, "level": v}));
                    }
                }
            })
            .ok();
        std::thread::Builder::new().name("wheel-hook".into()).spawn(imp::hook_loop).ok();
    }
    #[cfg(not(windows))]
    {
        let _ = (app, channel::<(i32, i32, i32)>, &TX);
        let _: Option<&Sender<(i32, i32, i32)>> = None;
    }
}

#[cfg(windows)]
mod imp {
    use super::TX;
    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
    use windows::Win32::UI::WindowsAndMessaging::*;

    unsafe extern "system" fn proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && w.0 as u32 == WM_MOUSEWHEEL {
            let info = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
            let delta = ((info.mouseData >> 16) & 0xFFFF) as u16 as i16 as i32;
            let root = unsafe { GetAncestor(WindowFromPoint(info.pt), GA_ROOT) };
            let mut buf = [0u16; 64];
            let n = unsafe { GetClassNameW(root, &mut buf) };
            let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            if class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd" {
                if let Some(tx) = TX.get() {
                    let _ = tx.send((info.pt.x, info.pt.y, delta));
                }
            }
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }

    pub fn hook_loop() {
        unsafe {
            let hinst = GetModuleHandleW(None).ok();
            let Ok(_h) = SetWindowsHookExW(WH_MOUSE_LL, Some(proc), hinst.map(|h| h.into()), 0) else {
                tracing::warn!("громкость колесом: хук мыши не поставился");
                return;
            };
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub fn taskbar_button_name(x: i32, y: i32) -> Option<String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let ua: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let el = ua.ElementFromPoint(POINT { x, y }).ok()?;
            let name = el.CurrentName().ok()?.to_string();
            let class = el.CurrentClassName().map(|c| c.to_string()).unwrap_or_default();
            let lower = class.to_lowercase();
            if lower.contains("tray") || lower.contains("notify") || name.trim().is_empty() {
                return None;
            }
            Some(name)
        }
    }
}
