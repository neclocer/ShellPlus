//! Работа с Windows: окна, клавиатура, запуск программ, питание.
//! Всё системное спрятано за cfg(windows); на других ОС — заглушки,
//! чтобы проект проверялся и собирался везде.

#[derive(Debug, Clone, Copy, serde::Serialize, PartialEq, Eq, Default)]
pub struct FullscreenState {
    /// Поверх открыто приложение на весь экран (видео, презентация, игра).
    pub busy: bool,
    /// Полноэкранная игра (Direct3D).
    pub game: bool,
}

#[derive(Debug, Clone, Copy, serde::Serialize, Default)]
pub struct PowerState {
    pub on_battery: bool,
    pub battery_percent: Option<u8>,
    pub saver: bool,
}

/// Разбирает сочетание вида "Ctrl+Shift+Esc" в список виртуальных кодов клавиш.
pub fn parse_combo(combo: &str) -> Result<Vec<u16>, String> {
    let mut out = vec![];
    for raw in combo.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let k = raw.to_lowercase();
        let vk: u16 = match k.as_str() {
            "ctrl" | "control" => 0x11,
            "shift" => 0x10,
            "alt" => 0x12,
            "win" | "super" | "meta" | "cmd" => 0x5B,
            "esc" | "escape" => 0x1B,
            "enter" | "return" => 0x0D,
            "tab" => 0x09,
            "space" => 0x20,
            "backspace" => 0x08,
            "delete" | "del" => 0x2E,
            "insert" | "ins" => 0x2D,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" | "pgup" => 0x21,
            "pagedown" | "pgdn" => 0x22,
            "up" | "arrowup" => 0x26,
            "down" | "arrowdown" => 0x28,
            "left" | "arrowleft" => 0x25,
            "right" | "arrowright" => 0x27,
            "printscreen" | "prtsc" => 0x2C,
            "capslock" => 0x14,
            "volumeup" => 0xAF,
            "volumedown" => 0xAE,
            "volumemute" | "mute" => 0xAD,
            "mediaplaypause" | "playpause" => 0xB3,
            "medianext" => 0xB0,
            "mediaprev" | "mediaprevious" => 0xB1,
            "plus" => 0xBB,
            "minus" => 0xBD,
            "comma" => 0xBC,
            "period" => 0xBE,
            _ => {
                if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
                    if (1..=24).contains(&n) {
                        0x70 + n - 1
                    } else {
                        return Err(format!("Неизвестная клавиша {raw}"));
                    }
                } else if k.chars().count() == 1 {
                    let c = k.chars().next().unwrap().to_ascii_uppercase();
                    if c.is_ascii_alphanumeric() {
                        c as u16
                    } else {
                        return Err(format!("Неизвестная клавиша {raw}"));
                    }
                } else {
                    return Err(format!("Неизвестная клавиша {raw}"));
                }
            }
        };
        out.push(vk);
    }
    if out.is_empty() {
        return Err("Пустое сочетание клавиш".into());
    }
    Ok(out)
}

#[cfg(windows)]
pub mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::Power::{GetSystemPowerStatus, SetSuspendState, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState,
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
    };
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, ShellExecuteW, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow, SW_HIDE, SW_SHOWNORMAL,
    };

    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    pub const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

    pub fn foreground_hwnd() -> isize {
        unsafe { GetForegroundWindow().0 as isize }
    }

    pub fn set_foreground(h: isize) {
        if h != 0 {
            unsafe {
                let _ = SetForegroundWindow(HWND(h as *mut _));
            }
        }
    }

    pub fn process_exe(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            r.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    /// AppUserModelID упакованной программы (MSIX/Store) по её процессу.
    pub fn process_aumid(pid: u32) -> Option<String> {
        use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let r = GetApplicationUserModelId(h, &mut len, Some(PWSTR(buf.as_mut_ptr())));
            let _ = CloseHandle(h);
            if r.0 != 0 || len == 0 {
                return None;
            }
            let n = buf.iter().position(|&c| c == 0).unwrap_or(len as usize);
            Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
        }
    }

    pub fn window_pid(h: isize) -> u32 {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid));
        }
        pid
    }

    /// Полный путь exe активного окна.
    pub fn foreground_exe_path() -> Option<String> {
        let h = foreground_hwnd();
        if h == 0 {
            return None;
        }
        process_exe(window_pid(h))
    }

    fn is_extended(vk: u16) -> bool {
        matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0xA3 | 0xA5 | 0x6F | 0x90)
    }

    fn key_input(vk: u16, up: bool) -> INPUT {
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        if is_extended(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
            },
        }
    }

    pub fn key_down(vk: i32) -> bool {
        unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
    }

    pub fn mouse_left_down() -> bool {
        // С учётом «левши»: основная кнопка мыши.
        let swapped = unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows::Win32::UI::WindowsAndMessaging::SM_SWAPBUTTON) } != 0;
        key_down(if swapped { 0x02 } else { 0x01 })
    }

    pub fn send_combo(keys: &[u16]) -> Result<(), String> {
        let mut inputs: Vec<INPUT> = keys.iter().map(|k| key_input(*k, false)).collect();
        inputs.extend(keys.iter().rev().map(|k| key_input(*k, true)));
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent as usize != inputs.len() {
            return Err("Windows не принял нажатие клавиш (возможно, активно окно с правами администратора)".into());
        }
        Ok(())
    }

    /// Отпускает модификаторы, которые пользователь мог ещё держать после хоткея колеса.
    pub fn release_modifiers() {
        let inputs: Vec<INPUT> = [0x10u16, 0x11, 0x12, 0x5B].iter().map(|k| key_input(*k, true)).collect();
        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn type_text(text: &str) -> Result<(), String> {
        let mut inputs = vec![];
        for unit in text.encode_utf16() {
            for up in [false, true] {
                let mut flags = KEYEVENTF_UNICODE;
                if up {
                    flags |= KEYEVENTF_KEYUP;
                }
                inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: 0 },
                    },
                });
            }
        }
        for chunk in inputs.chunks(200) {
            unsafe {
                SendInput(chunk, std::mem::size_of::<INPUT>() as i32);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        Ok(())
    }

    /// ShellExecute: открывает файл, папку, ссылку или запускает программу.
    pub fn shell_execute(file: &str, args: &str, verb: &str, dir: &str, show: bool) -> Result<(), String> {
        let file_h = HSTRING::from(file);
        let args_h = HSTRING::from(args);
        let verb_h = HSTRING::from(verb);
        let dir_h = HSTRING::from(dir);
        let r = unsafe {
            ShellExecuteW(
                None,
                if verb.is_empty() { PCWSTR::null() } else { PCWSTR(verb_h.as_ptr()) },
                PCWSTR(file_h.as_ptr()),
                if args.is_empty() { PCWSTR::null() } else { PCWSTR(args_h.as_ptr()) },
                if dir.is_empty() { PCWSTR::null() } else { PCWSTR(dir_h.as_ptr()) },
                if show { SW_SHOWNORMAL } else { SW_HIDE },
            )
        };
        let code = r.0 as isize;
        if code <= 32 {
            return Err(match code {
                2 => format!("Файл не найден: {file}"),
                3 => format!("Путь не найден: {file}"),
                5 => "Доступ запрещён или запуск отменён".into(),
                31 => format!("Нет программы для открытия: {file}"),
                _ => format!("Не удалось открыть {file} (код {code})"),
            });
        }
        Ok(())
    }

    pub fn run_script(shell: &str, code: &str, hidden: bool) -> Result<(), String> {
        let flags = if hidden { CREATE_NO_WINDOW } else { CREATE_NEW_CONSOLE };
        let mut cmd = match shell {
            "cmd" => {
                let mut c = std::process::Command::new("cmd.exe");
                c.arg(if hidden { "/C" } else { "/K" }).raw_arg(code);
                c
            }
            "bat" => {
                let path = std::env::temp_dir().join(format!("shellplus-{}.bat", std::process::id()));
                std::fs::write(&path, code.replace('\n', "\r\n")).map_err(|e| e.to_string())?;
                let mut c = std::process::Command::new("cmd.exe");
                c.arg(if hidden { "/C" } else { "/K" }).arg(path);
                c
            }
            _ => {
                let mut c = std::process::Command::new("powershell.exe");
                c.args(["-NoProfile", "-ExecutionPolicy", "Bypass"]);
                if !hidden {
                    c.arg("-NoExit");
                }
                c.arg("-Command").arg(code);
                c
            }
        };
        cmd.creation_flags(flags).spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn powershell_hidden(code: &str) -> Result<(), String> {
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", code])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn lock() -> Result<(), String> {
        unsafe { LockWorkStation().map_err(|e| e.to_string()) }
    }

    pub fn sleep() -> Result<(), String> {
        let ok = unsafe { SetSuspendState(false, false, false) };
        if ok { Ok(()) } else { Err("Windows не перешла в сон".into()) }
    }

    pub fn shutdown(restart: bool) -> Result<(), String> {
        std::process::Command::new("shutdown.exe")
            .args([if restart { "/r" } else { "/s" }, "/t", "0"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn fullscreen_state() -> FullscreenState {
        match unsafe { SHQueryUserNotificationState() } {
            Ok(s) if s == QUNS_RUNNING_D3D_FULL_SCREEN => FullscreenState { busy: true, game: true },
            Ok(s) if s == QUNS_BUSY || s == QUNS_PRESENTATION_MODE => FullscreenState { busy: true, game: false },
            _ => FullscreenState::default(),
        }
    }

    pub fn power_state() -> PowerState {
        let mut s = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
            return PowerState::default();
        }
        PowerState {
            on_battery: s.ACLineStatus == 0,
            battery_percent: if s.BatteryLifePercent <= 100 { Some(s.BatteryLifePercent) } else { None },
            saver: s.SystemStatusFlag == 1,
        }
    }
}

#[cfg(not(windows))]
pub mod imp {
    use super::*;
    const NOT_WIN: &str = "Доступно только в Windows";
    pub fn foreground_hwnd() -> isize {
        0
    }
    pub fn set_foreground(_h: isize) {}
    pub fn foreground_exe_path() -> Option<String> {
        None
    }
    pub fn send_combo(_keys: &[u16]) -> Result<(), String> {
        Err(NOT_WIN.into())
    }
    pub fn key_down(_vk: i32) -> bool {
        false
    }
    pub fn process_aumid(_pid: u32) -> Option<String> {
        None
    }
    pub fn mouse_left_down() -> bool {
        false
    }
    pub fn release_modifiers() {}
    pub fn type_text(_t: &str) -> Result<(), String> {
        Err(NOT_WIN.into())
    }
    pub fn shell_execute(file: &str, _args: &str, _verb: &str, _dir: &str, _show: bool) -> Result<(), String> {
        std::process::Command::new("xdg-open").arg(file).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    pub fn run_script(_shell: &str, code: &str, _hidden: bool) -> Result<(), String> {
        std::process::Command::new("sh").arg("-c").arg(code).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    pub fn powershell_hidden(_code: &str) -> Result<(), String> {
        Err(NOT_WIN.into())
    }
    pub fn lock() -> Result<(), String> {
        Err(NOT_WIN.into())
    }
    pub fn sleep() -> Result<(), String> {
        Err(NOT_WIN.into())
    }
    pub fn shutdown(_restart: bool) -> Result<(), String> {
        Err(NOT_WIN.into())
    }
    pub fn fullscreen_state() -> FullscreenState {
        FullscreenState::default()
    }
    pub fn power_state() -> PowerState {
        PowerState::default()
    }
}

/// Имя exe активной программы в нижнем регистре, например "code.exe".
pub fn foreground_exe_name() -> Option<String> {
    let p = imp::foreground_exe_path()?;
    std::path::Path::new(&p).file_name().map(|s| s.to_string_lossy().to_lowercase())
}

pub fn volume(kind: &str) -> Result<(), String> {
    let vk = match kind {
        "up" => 0xAF,
        "down" => 0xAE,
        _ => 0xAD,
    };
    imp::send_combo(&[vk])
}

pub fn brightness(delta: i32) -> Result<(), String> {
    let code = format!(
        "$b=(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness; \
         $n=[Math]::Max(0,[Math]::Min(100,$b+({delta}))); \
         Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness=[byte]$n}}"
    );
    imp::powershell_hidden(&code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_parsing() {
        assert_eq!(parse_combo("Ctrl+Shift+Esc").unwrap(), vec![0x11, 0x10, 0x1B]);
        assert_eq!(parse_combo("alt+f4").unwrap(), vec![0x12, 0x73]);
        assert_eq!(parse_combo("Win+D").unwrap(), vec![0x5B, 'D' as u16]);
        assert!(parse_combo("Ctrl+Банан").is_err());
        assert!(parse_combo("").is_err());
    }
}
