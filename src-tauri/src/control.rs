use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

type R<T> = Result<T, String>;

#[derive(Serialize, Clone, Debug, Default)]
pub struct AudioSession {
    pub pid: u32,
    pub name: String,
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    pub active: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub default: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct SleepTimer {
    pub action: String,
    pub at: i64,
}

static SLEEP: Mutex<Option<SleepTimer>> = Mutex::new(None);

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn sleep_label(action: &str) -> &'static str {
    match action {
        "shutdown" => "выключение",
        "lock" => "блокировка",
        "pause" => "пауза музыки",
        "hibernate" => "сон",
        _ => "сон",
    }
}

#[tauri::command]
pub async fn cc_status(app: AppHandle) -> Value {
    let dnd = app.state::<crate::AppState>().config.read().get_bool("general", "dnd");
    let st = tauri::async_runtime::spawn_blocking(|| {
        let (vol, muted) = imp::volume().unwrap_or((0.0, false));
        json!({
            "wifi": imp::radio("wifi"),
            "bluetooth": imp::radio("bluetooth"),
            "mic_muted": imp::mic_muted(),
            "volume": vol,
            "muted": muted,
        })
    })
    .await
    .unwrap_or(json!({}));
    let p = crate::system::imp::power_state();
    let mut v = st;
    v["dnd"] = json!(dnd);
    v["battery"] = json!(p.battery_percent);
    v["on_battery"] = json!(p.on_battery);
    v["sleep_timer"] = json!(SLEEP.lock().clone());
    v
}

#[tauri::command]
pub async fn cc_radio(kind: String, on: bool) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || imp::set_radio(&kind, on)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cc_mic(muted: bool) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || imp::set_mic(muted)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cc_dnd(app: AppHandle, on: bool) -> R<()> {
    set_dnd(&app, on)
}

pub fn set_dnd(app: &AppHandle, on: bool) -> R<()> {
    let mut g = app.state::<crate::AppState>().config.read().section("general");
    g["dnd"] = json!(on);
    let windows = g["dnd_windows"].as_bool().unwrap_or(true);
    crate::commands::apply_section(app, "general", g)?;
    if windows {
        if let Err(e) = imp::set_windows_toasts(!on) {
            tracing::warn!("не беспокоить: уведомления Windows не переключились: {e}");
        }
    }
    let _ = app.emit("island://dnd", on);
    Ok(())
}

#[tauri::command]
pub async fn cc_brightness_get() -> Option<u32> {
    tauri::async_runtime::spawn_blocking(imp::brightness_get).await.ok().flatten()
}

#[tauri::command]
pub async fn cc_brightness_set(level: u32) -> R<()> {
    let level = level.min(100);
    let code = format!(
        "Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness=[byte]{level}}}"
    );
    crate::system::imp::powershell_hidden(&code)
}

#[tauri::command]
pub async fn audio_sessions() -> Vec<AudioSession> {
    tauri::async_runtime::spawn_blocking(imp::sessions).await.unwrap_or_default()
}

#[tauri::command]
pub async fn audio_session_set(pid: u32, volume: Option<f32>, muted: Option<bool>) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || imp::session_set(pid, volume.map(|v| v.clamp(0.0, 1.0)), muted)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn audio_devices(input: Option<bool>) -> Vec<AudioDevice> {
    let input = input.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || imp::devices(input)).await.unwrap_or_default()
}

#[tauri::command]
pub async fn audio_set_default(id: String) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || imp::set_default(&id)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sleep_timer_set(app: AppHandle, minutes: f64, action: String) -> R<()> {
    start_sleep_timer(&app, minutes, &action)
}

#[tauri::command]
pub async fn sleep_timer_cancel(app: AppHandle) {
    *SLEEP.lock() = None;
    let _ = app.emit("cc://sleep", Value::Null);
}

pub fn start_sleep_timer(app: &AppHandle, minutes: f64, action: &str) -> R<()> {
    if !(0.1..=24.0 * 60.0).contains(&minutes) {
        return Err("Таймер сна: от 1 минуты до 24 часов".into());
    }
    let action = match action {
        "shutdown" | "lock" | "pause" | "sleep" => action.to_string(),
        _ => "sleep".to_string(),
    };
    let at = now_ms() + (minutes * 60_000.0) as i64;
    let t = SleepTimer { action: action.clone(), at };
    *SLEEP.lock() = Some(t.clone());
    let _ = app.emit("cc://sleep", json!(t));
    let _ = app.emit("island://notify", json!({"kind": "timer", "icon": "Moon", "title": "Таймер сна", "body": format!("{}: через {} мин", sleep_label(&action), minutes.round())}));
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let cur = SLEEP.lock().clone();
        let Some(cur) = cur else { return };
        if cur.at != at {
            return;
        }
        if now_ms() >= at {
            *SLEEP.lock() = None;
            let _ = app.emit("cc://sleep", Value::Null);
            tracing::info!("таймер сна сработал: {}", cur.action);
            let res = match cur.action.as_str() {
                "shutdown" => crate::system::imp::shutdown(false),
                "lock" => crate::system::imp::lock(),
                "pause" => app.state::<crate::AppState>().media.tx.send(crate::media::MediaCmd::Pause).map_err(|e| e.to_string()),
                _ => crate::system::imp::sleep(),
            };
            if let Err(e) = res {
                let _ = app.emit("island://notify", json!({"kind": "error", "title": "Таймер сна", "body": e}));
            }
            return;
        }
    });
    Ok(())
}

pub fn virtual_desktop(cmd: &str) -> R<()> {
    let keys: &[u16] = match cmd {
        "next" => &[0x5B, 0x11, 0x27],
        "prev" => &[0x5B, 0x11, 0x25],
        "new" => &[0x5B, 0x11, 0x44],
        "close" => &[0x5B, 0x11, 0x73],
        "view" => &[0x5B, 0x09],
        _ => return Err("Неизвестная команда рабочего стола".into()),
    };
    crate::system::imp::send_combo(keys)
}

#[tauri::command]
pub async fn vdesk(cmd: String) -> R<()> {
    virtual_desktop(&cmd)
}

#[cfg(windows)]
#[allow(non_snake_case)]
mod imp {
    use super::{AudioDevice, AudioSession};
    use std::ffi::c_void;
    use windows::core::{Interface, HSTRING, PCWSTR};
    use windows::Devices::Radios::{Radio, RadioKind, RadioState};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::System::Com::*;

    #[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: windows_core::IUnknown {
        fn GetMixFormat(&self, a: PCWSTR, b: *mut *mut c_void) -> windows_core::HRESULT;
        fn GetDeviceFormat(&self, a: PCWSTR, b: i32, c: *mut *mut c_void) -> windows_core::HRESULT;
        fn ResetDeviceFormat(&self, a: PCWSTR) -> windows_core::HRESULT;
        fn SetDeviceFormat(&self, a: PCWSTR, b: *mut c_void, c: *mut c_void) -> windows_core::HRESULT;
        fn GetProcessingPeriod(&self, a: PCWSTR, b: i32, c: *mut i64, d: *mut i64) -> windows_core::HRESULT;
        fn SetProcessingPeriod(&self, a: PCWSTR, b: *mut i64) -> windows_core::HRESULT;
        fn GetShareMode(&self, a: PCWSTR, b: *mut c_void) -> windows_core::HRESULT;
        fn SetShareMode(&self, a: PCWSTR, b: *mut c_void) -> windows_core::HRESULT;
        fn GetPropertyValue(&self, a: PCWSTR, b: *const c_void, c: *mut c_void) -> windows_core::HRESULT;
        fn SetPropertyValue(&self, a: PCWSTR, b: *const c_void, c: *const c_void) -> windows_core::HRESULT;
        fn SetDefaultEndpoint(&self, id: PCWSTR, role: u32) -> windows_core::HRESULT;
        fn SetEndpointVisibility(&self, a: PCWSTR, b: i32) -> windows_core::HRESULT;
    }

    const CLSID_POLICY_CONFIG: windows_core::GUID = windows_core::GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    fn com() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
        com();
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
    }

    fn render_volume() -> windows::core::Result<IAudioEndpointVolume> {
        unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None) }
    }

    pub fn volume() -> Option<(f32, bool)> {
        let ep = render_volume().ok()?;
        unsafe { Some((ep.GetMasterVolumeLevelScalar().ok()?, ep.GetMute().ok()?.as_bool())) }
    }

    fn radio_kind(kind: &str) -> RadioKind {
        if kind == "bluetooth" {
            RadioKind::Bluetooth
        } else {
            RadioKind::WiFi
        }
    }

    fn find_radio(kind: &str) -> Option<Radio> {
        com();
        let want = radio_kind(kind);
        let radios = Radio::GetRadiosAsync().ok()?.join().ok()?;
        (0..radios.Size().ok()?).filter_map(|i| radios.GetAt(i).ok()).find(|r| r.Kind().ok() == Some(want))
    }

    pub fn radio(kind: &str) -> Option<bool> {
        let r = find_radio(kind)?;
        Some(r.State().ok()? == RadioState::On)
    }

    pub fn set_radio(kind: &str, on: bool) -> Result<(), String> {
        let _ = Radio::RequestAccessAsync().and_then(|op| op.join());
        let r = find_radio(kind).ok_or_else(|| if kind == "bluetooth" { "Bluetooth не найден".to_string() } else { "Wi‑Fi адаптер не найден".to_string() })?;
        let status = r
            .SetStateAsync(if on { RadioState::On } else { RadioState::Off })
            .and_then(|op| op.join())
            .map_err(|e| e.to_string())?;
        if status.0 != 1 {
            return Err("Windows не разрешила переключить радио. Попробуй в параметрах Windows".into());
        }
        Ok(())
    }

    fn capture_volume() -> windows::core::Result<IAudioEndpointVolume> {
        unsafe { enumerator()?.GetDefaultAudioEndpoint(eCapture, eCommunications)?.Activate(CLSCTX_ALL, None) }
    }

    pub fn mic_muted() -> Option<bool> {
        let ep = capture_volume().ok()?;
        unsafe { ep.GetMute().ok().map(|b| b.as_bool()) }
    }

    pub fn set_mic(muted: bool) -> Result<(), String> {
        let ep = capture_volume().map_err(|_| "Микрофон не найден".to_string())?;
        unsafe { ep.SetMute(muted, std::ptr::null()).map_err(|e| e.to_string()) }
    }

    pub fn sessions() -> Vec<AudioSession> {
        let mut out: Vec<AudioSession> = vec![];
        let res: windows::core::Result<()> = (|| unsafe {
            let dev = enumerator()?.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let mgr: IAudioSessionManager2 = dev.Activate(CLSCTX_ALL, None)?;
            let list = mgr.GetSessionEnumerator()?;
            let n = list.GetCount()?;
            for i in 0..n {
                let Ok(ctl) = list.GetSession(i) else { continue };
                let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                if ctl2.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK {
                    continue;
                }
                let state = ctl.GetState().unwrap_or(AudioSessionStateInactive);
                if state == AudioSessionStateExpired {
                    continue;
                }
                let pid = ctl2.GetProcessId().unwrap_or(0);
                if pid == 0 || pid == std::process::id() {
                    continue;
                }
                let Ok(vol) = ctl.cast::<ISimpleAudioVolume>() else { continue };
                let exe = crate::system::imp::process_exe(pid).unwrap_or_default();
                let mut name = ctl.GetDisplayName().ok().and_then(|p| {
                    let s = p.to_string().ok();
                    CoTaskMemFree(Some(p.0 as *const _));
                    s
                }).unwrap_or_default();
                if name.is_empty() || name.starts_with('@') {
                    name = std::path::Path::new(&exe).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| format!("PID {pid}"));
                }
                let s = AudioSession {
                    pid,
                    name,
                    exe,
                    volume: vol.GetMasterVolume().unwrap_or(1.0),
                    muted: vol.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                    active: state == AudioSessionStateActive,
                };
                if let Some(e) = out.iter_mut().find(|x| x.pid == pid) {
                    e.active |= s.active;
                } else {
                    out.push(s);
                }
            }
            Ok(())
        })();
        if let Err(e) = res {
            tracing::debug!("сессии звука: {e}");
        }
        out.sort_by(|a, b| b.active.cmp(&a.active).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        out
    }

    pub fn session_set(pid: u32, volume: Option<f32>, muted: Option<bool>) -> Result<(), String> {
        unsafe {
            let dev = enumerator().and_then(|e| e.GetDefaultAudioEndpoint(eRender, eConsole)).map_err(|e| e.to_string())?;
            let mgr: IAudioSessionManager2 = dev.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
            let list = mgr.GetSessionEnumerator().map_err(|e| e.to_string())?;
            let mut found = false;
            for i in 0..list.GetCount().map_err(|e| e.to_string())? {
                let Ok(ctl) = list.GetSession(i) else { continue };
                let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                if ctl2.GetProcessId().unwrap_or(0) != pid {
                    continue;
                }
                let Ok(vol) = ctl.cast::<ISimpleAudioVolume>() else { continue };
                if let Some(v) = volume {
                    let _ = vol.SetMasterVolume(v, std::ptr::null());
                }
                if let Some(m) = muted {
                    let _ = vol.SetMute(m, std::ptr::null());
                }
                found = true;
            }
            if found { Ok(()) } else { Err("Программа больше не играет звук".into()) }
        }
    }

    fn device_id(d: &IMMDevice) -> Option<String> {
        unsafe {
            let p = d.GetId().ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        }
    }

    pub fn devices(input: bool) -> Vec<AudioDevice> {
        let flow = if input { eCapture } else { eRender };
        let mut out = vec![];
        unsafe {
            let Ok(en) = enumerator() else { return out };
            let def = en.GetDefaultAudioEndpoint(flow, eConsole).ok().and_then(|d| device_id(&d)).unwrap_or_default();
            let Ok(col) = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return out };
            for i in 0..col.GetCount().unwrap_or(0) {
                let Ok(d) = col.Item(i) else { continue };
                let Some(id) = device_id(&d) else { continue };
                let name = d
                    .OpenPropertyStore(STGM_READ)
                    .ok()
                    .and_then(|st| st.GetValue(&PKEY_Device_FriendlyName).ok())
                    .and_then(|v| {
                        let p = PropVariantToStringAlloc(&v).ok()?;
                        let s = p.to_string().ok();
                        CoTaskMemFree(Some(p.0 as *const _));
                        s
                    })
                    .unwrap_or_else(|| "Устройство".into());
                out.push(AudioDevice { default: id == def, id, name });
            }
        }
        out
    }

    pub fn set_default(id: &str) -> Result<(), String> {
        com();
        unsafe {
            let pc: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL).map_err(|e| format!("Смена устройства недоступна: {e}"))?;
            let h = HSTRING::from(id);
            for role in [0u32, 1, 2] {
                pc.SetDefaultEndpoint(PCWSTR(h.as_ptr()), role).ok().map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn set_windows_toasts(enabled: bool) -> Result<(), String> {
        use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD};
        let v: u32 = if enabled { 1 } else { 0 };
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications"),
                &HSTRING::from("ToastEnabled"),
                REG_DWORD.0,
                Some(&v as *const u32 as *const _),
                4,
            )
        };
        if r.is_ok() { Ok(()) } else { Err(format!("код {}", r.0)) }
    }

    pub fn brightness_get() -> Option<u32> {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness"])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{AudioDevice, AudioSession};
    pub fn volume() -> Option<(f32, bool)> {
        Some((0.5, false))
    }
    pub fn radio(_k: &str) -> Option<bool> {
        None
    }
    pub fn set_radio(_k: &str, _on: bool) -> Result<(), String> {
        Err("Только в Windows".into())
    }
    pub fn mic_muted() -> Option<bool> {
        None
    }
    pub fn set_mic(_m: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn sessions() -> Vec<AudioSession> {
        vec![]
    }
    pub fn session_set(_p: u32, _v: Option<f32>, _m: Option<bool>) -> Result<(), String> {
        Ok(())
    }
    pub fn devices(_i: bool) -> Vec<AudioDevice> {
        vec![]
    }
    pub fn set_default(_id: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn set_windows_toasts(_e: bool) -> Result<(), String> {
        Ok(())
    }
    pub fn brightness_get() -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_labels() {
        assert_eq!(sleep_label("shutdown"), "выключение");
        assert_eq!(sleep_label("xx"), "сон");
    }

    #[test]
    fn vdesk_unknown() {
        assert!(virtual_desktop("zzz").is_err());
    }
}

pub fn mic_muted() -> Option<bool> {
    imp::mic_muted()
}

pub fn set_mic(muted: bool) -> R<()> {
    imp::set_mic(muted)
}

pub fn match_session<'a>(sessions: &'a [AudioSession], hint: &str) -> Option<&'a AudioSession> {
    let h = hint.to_lowercase();
    if h.trim().is_empty() {
        return None;
    }
    let stem = |s: &AudioSession| std::path::Path::new(&s.exe).file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    sessions
        .iter()
        .filter_map(|s| {
            let n = s.name.to_lowercase();
            let st = stem(s);
            let exe = s.exe.to_lowercase();
            let score = if !exe.is_empty() && (exe == h || h.ends_with(&format!("\\{st}.exe"))) {
                100
            } else if !n.is_empty() && h.starts_with(&n) {
                80 + n.len() as i32
            } else if !st.is_empty() && (h.starts_with(&st) || h.contains(&format!(" {st}"))) {
                60 + st.len() as i32
            } else if !n.is_empty() && h.contains(&n) {
                40 + n.len() as i32
            } else {
                return None;
            };
            Some((score + if s.active { 5 } else { 0 }, s))
        })
        .max_by_key(|(sc, _)| *sc)
        .map(|(_, s)| s)
}

pub fn step_app(hint: &str, delta: f32) -> Option<(String, f32)> {
    let list = imp::sessions();
    let s = match_session(&list, hint)?.clone();
    let stem = std::path::Path::new(&s.exe).file_name().map(|x| x.to_string_lossy().to_lowercase());
    let v = (s.volume + delta).clamp(0.0, 1.0);
    for other in list.iter().filter(|o| o.pid == s.pid || (stem.is_some() && std::path::Path::new(&o.exe).file_name().map(|x| x.to_string_lossy().to_lowercase()) == stem)) {
        let _ = imp::session_set(other.pid, Some(v), Some(false));
    }
    Some((s.name, v))
}

#[tauri::command]
pub async fn audio_app_step(app: AppHandle, hint: String, delta: f32) -> Option<(String, f32)> {
    let r = tauri::async_runtime::spawn_blocking(move || step_app(&hint, delta.clamp(-0.5, 0.5))).await.ok().flatten();
    if let Some((name, v)) = &r {
        let _ = app.emit_to("island", "island://osd", json!({"title": name, "level": v}));
    }
    r
}

#[cfg(test)]
mod match_tests {
    use super::*;

    fn s(pid: u32, name: &str, exe: &str) -> AudioSession {
        AudioSession { pid, name: name.into(), exe: exe.into(), volume: 0.5, muted: false, active: true }
    }

    #[test]
    fn matches_taskbar_names() {
        let list = vec![s(1, "chrome", "C:\\Google\\chrome.exe"), s(2, "Spotify", "C:\\Spotify\\Spotify.exe"), s(3, "Discord", "C:\\Discord\\Discord.exe")];
        assert_eq!(match_session(&list, "Google Chrome - 2 running windows").unwrap().pid, 1);
        assert_eq!(match_session(&list, "Spotify Premium").unwrap().pid, 2);
        assert_eq!(match_session(&list, "C:\\Discord\\Discord.exe").unwrap().pid, 3);
        assert!(match_session(&list, "Блокнот").is_none());
        assert!(match_session(&list, "").is_none());
    }
}
