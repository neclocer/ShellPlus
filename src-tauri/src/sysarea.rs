//! Системная зона дока (когда панель задач Windows спрятана): «Пуск», язык ввода,
//! громкость, сеть, часы и доступ к настоящему трею.
//!
//! Трей: значки других программ в Windows 11 рисуются внутри панели задач (XAML),
//! и прочитать их снаружи надёжно нельзя, а подменять хост трея опасно. Поэтому кнопка
//! трея на время показывает настоящую панель задач и ставит фокус на её значки (Win+B),
//! а когда ушёл оттуда — панель снова прячется.

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

type R<T> = Result<T, String>;

#[tauri::command]
pub async fn sys_status() -> Value {
    tauri::async_runtime::spawn_blocking(|| {
        let (vol, muted) = imp::volume().unwrap_or((0.0, false));
        let (connected, internet) = imp::network();
        json!({ "lang": imp::lang(), "volume": vol, "muted": muted, "connected": connected, "internet": internet })
    })
    .await
    .unwrap_or(json!({}))
}

#[tauri::command]
pub async fn sys_set_volume(level: f32) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || imp::set_volume(level.clamp(0.0, 1.0))).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sys_toggle_mute() -> R<()> {
    tauri::async_runtime::spawn_blocking(imp::toggle_mute).await.map_err(|e| e.to_string())?
}

/// Следующая раскладка в окне, где пользователь печатал до клика по доку.
#[tauri::command]
pub async fn sys_lang_next(app: AppHandle) -> R<()> {
    let prev = app.state::<crate::AppState>().prev_foreground.load(std::sync::atomic::Ordering::SeqCst);
    imp::lang_next(prev)
}

/// Открыть настоящее меню «Пуск» Windows.
#[tauri::command]
pub async fn sys_start() -> R<()> {
    crate::system::imp::send_combo(&[0x5B])
}

#[tauri::command]
pub async fn sys_open(kind: String) -> R<()> {
    let target = match kind.as_str() {
        "network" => "ms-availablenetworks:",
        "network_settings" => "ms-settings:network",
        "sound" => "ms-settings:sound",
        "taskbar" => "ms-settings:taskbar",
        "mixer" => "sndvol.exe",
        "datetime" => "ms-settings:dateandtime",
        "language" => "ms-settings:regionlanguage",
        _ => return Err("неизвестный раздел".into()),
    };
    crate::system::imp::shell_execute(target, "", "open", "", true)
}

/// Показать настоящий трей Windows на время.
#[tauri::command]
pub async fn sys_tray() -> R<()> {
    crate::winutil::taskbar_peek();
    std::thread::sleep(std::time::Duration::from_millis(150));
    // Win+B ставит фокус на кнопку «Показать скрытые значки», Enter открывает их список.
    crate::system::imp::send_combo(&[0x5B, 0x42])?;
    std::thread::sleep(std::time::Duration::from_millis(200));
    crate::system::imp::send_combo(&[0x0D])
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, PostMessageW};

    fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
            dev.Activate(CLSCTX_ALL, None)
        }
    }

    pub fn volume() -> Option<(f32, bool)> {
        let ep = endpoint().ok()?;
        unsafe { Some((ep.GetMasterVolumeLevelScalar().ok()?, ep.GetMute().ok()?.as_bool())) }
    }

    pub fn set_volume(v: f32) -> Result<(), String> {
        let ep = endpoint().map_err(|e| e.to_string())?;
        unsafe {
            if ep.GetMute().map(|m| m.as_bool()).unwrap_or(false) && v > 0.0 {
                let _ = ep.SetMute(false, std::ptr::null());
            }
            ep.SetMasterVolumeLevelScalar(v, std::ptr::null()).map_err(|e| e.to_string())
        }
    }

    pub fn toggle_mute() -> Result<(), String> {
        let ep = endpoint().map_err(|e| e.to_string())?;
        unsafe {
            let m = ep.GetMute().map_err(|e| e.to_string())?.as_bool();
            ep.SetMute(!m, std::ptr::null()).map_err(|e| e.to_string())
        }
    }

    pub fn network() -> (bool, bool) {
        use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV6_INTERNET};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(nlm) = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL) else { return (true, true) };
            let connected = nlm.IsConnected().map(|b| b.as_bool()).unwrap_or(true);
            let internet = nlm
                .GetConnectivity()
                .map(|c| c.0 & (NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0) != 0)
                .unwrap_or(connected);
            (connected, internet)
        }
    }

    fn target(prev: isize) -> HWND {
        unsafe {
            let fg = GetForegroundWindow();
            let own = std::process::id();
            if !fg.0.is_null() && crate::system::imp::window_pid(fg.0 as isize) != own {
                return fg;
            }
            HWND(prev as *mut _)
        }
    }

    pub fn lang() -> String {
        unsafe {
            let h = target(0);
            let tid = if h.0.is_null() { 0 } else { GetWindowThreadProcessId(h, None) };
            let hkl = GetKeyboardLayout(tid);
            let langid = (hkl.0 as usize & 0xFFFF) as u16;
            let primary = langid & 0x3FF;
            match primary {
                0x19 => "РУС".into(),
                0x09 => "ENG".into(),
                0x22 => "УКР".into(),
                0x23 => "БЕЛ".into(),
                0x3F => "ҚАЗ".into(),
                0x07 => "DEU".into(),
                0x0C => "FRA".into(),
                0x0A => "ESP".into(),
                0x13 => "NLD".into(),
                0x15 => "POL".into(),
                _ => format!("{langid:04X}"),
            }
        }
    }

    pub fn lang_next(prev: isize) -> Result<(), String> {
        unsafe {
            let h = target(prev);
            if h.0.is_null() {
                return Err("нет окна, в котором сменить язык".into());
            }
            // WM_INPUTLANGCHANGEREQUEST с HKL_NEXT.
            PostMessageW(Some(h), 0x0050, WPARAM(0), LPARAM(1)).map_err(|e| e.to_string())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn volume() -> Option<(f32, bool)> {
        Some((0.5, false))
    }
    pub fn set_volume(_v: f32) -> Result<(), String> {
        Ok(())
    }
    pub fn toggle_mute() -> Result<(), String> {
        Ok(())
    }
    pub fn network() -> (bool, bool) {
        (true, true)
    }
    pub fn lang() -> String {
        "РУС".into()
    }
    pub fn lang_next(_prev: isize) -> Result<(), String> {
        Ok(())
    }
}
