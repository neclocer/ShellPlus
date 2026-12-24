//! Связка с Windhawk (https://windhawk.net), отдельной программой с открытым кодом (GPL-3.0),
//! которая делает глубокие моды в саму Windows. ShellPlus её НЕ встраивает и чужой код никуда
//! не внедряет: мы только находим установленный Windhawk, читаем список его модов и даём открыть
//! его интерфейс. Включение и выключение мода делается в самом Windhawk, где это безопасно.

use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Default)]
pub struct WindhawkStatus {
    pub installed: bool,
    pub running: bool,
    pub path: String,
    pub exe: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WindhawkMod {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    /// true/false если удалось прочитать, иначе None (управляется в самом Windhawk).
    pub enabled: Option<bool>,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

    fn reg_str(root: HKEY, key: &str, value: &str) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut n = (buf.len() * 2) as u32;
        let r = unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(value), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut n)) };
        if r != ERROR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&buf[..len])).filter(|s| !s.is_empty())
    }

    fn reg_dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
        let mut v = 0u32;
        let mut n = 4u32;
        let r = unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(value), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut n)) };
        (r == ERROR_SUCCESS).then_some(v)
    }

    /// Папка установки Windhawk: из реестра или из обычных мест.
    fn install_dir() -> Option<PathBuf> {
        for (root, key) in [
            (HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Windhawk"),
            (HKEY_CURRENT_USER, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Windhawk"),
        ] {
            if let Some(loc) = reg_str(root, key, "InstallLocation").or_else(|| reg_str(root, key, "InstallFolder")) {
                let p = PathBuf::from(loc);
                if p.exists() {
                    return Some(p);
                }
            }
        }
        for env in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(base) = std::env::var(env) {
                let p = Path::new(&base).join("Windhawk");
                if p.join("windhawk.exe").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn status() -> WindhawkStatus {
        let dir = install_dir();
        let exe = dir.as_ref().map(|d| d.join("windhawk.exe")).filter(|p| p.exists());
        let running = unsafe { FindWindowW(&HSTRING::from("Windhawk_Main"), None).is_ok() };
        WindhawkStatus {
            installed: dir.is_some(),
            running,
            path: dir.map(|d| d.display().to_string()).unwrap_or_default(),
            exe: exe.map(|p| p.display().to_string()).unwrap_or_default(),
        }
    }

    /// Шапка мода Windhawk (// ==WindhawkMod==) из исходника.
    fn parse_wh_header(src: &str) -> std::collections::HashMap<String, String> {
        use std::collections::HashMap;
        let mut f = HashMap::new();
        let mut inside = false;
        for line in src.lines() {
            let t = line.trim();
            if t.starts_with("// ==WindhawkMod==") {
                inside = true;
                continue;
            }
            if t.starts_with("// ==/WindhawkMod==") {
                break;
            }
            if inside {
                if let Some(rest) = t.strip_prefix("//").map(|s| s.trim()) {
                    if let Some(rest) = rest.strip_prefix('@') {
                        let mut p = rest.splitn(2, char::is_whitespace);
                        if let Some(k) = p.next() {
                            f.insert(k.to_lowercase(), p.next().unwrap_or("").trim().to_string());
                        }
                    }
                }
            }
        }
        f
    }

    /// Включён ли мод, по реестру Windhawk. None — не удалось прочитать.
    fn mod_enabled(id: &str) -> Option<bool> {
        let key = format!("SOFTWARE\\Windhawk\\Engine\\ModsWritable\\{id}");
        // В разных версиях поле называется по-разному; читаем что есть, иначе не знаем.
        if let Some(d) = reg_dword(HKEY_CURRENT_USER, &key, "Disabled") {
            return Some(d == 0);
        }
        reg_dword(HKEY_CURRENT_USER, &key, "Enabled").map(|d| d != 0)
    }

    pub fn mods() -> Vec<WindhawkMod> {
        let Some(dir) = install_dir() else { return vec![] };
        let mut out = vec![];
        let mut seen = std::collections::HashSet::new();
        // Исходники модов лежат в нескольких папках: установленные и авторские.
        for sub in ["ModsSource", "ModsWritable", "Mods"] {
            let d = dir.join(sub);
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                // Файлы вида <id>.wh.cpp
                let Some(id) = name.strip_suffix(".wh.cpp") else { continue };
                if !seen.insert(id.to_string()) {
                    continue;
                }
                let Ok(src) = std::fs::read_to_string(&p) else { continue };
                let f = parse_wh_header(&src);
                out.push(WindhawkMod {
                    id: id.to_string(),
                    name: f.get("name").cloned().unwrap_or_else(|| id.to_string()),
                    description: f.get("description").cloned().unwrap_or_default(),
                    version: f.get("version").cloned().unwrap_or_default(),
                    author: f.get("author").cloned().unwrap_or_default(),
                    enabled: mod_enabled(id),
                });
            }
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }

    /// Открыть интерфейс Windhawk (в нём пользователь включает и выключает моды).
    pub fn open() -> Result<(), String> {
        let st = status();
        if st.exe.is_empty() {
            return Err("Windhawk не найден".into());
        }
        crate::system::imp::shell_execute(&st.exe, "", "open", "", true)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn status() -> WindhawkStatus {
        WindhawkStatus::default()
    }
    pub fn mods() -> Vec<WindhawkMod> {
        vec![]
    }
    pub fn open() -> Result<(), String> {
        Err("только для Windows".into())
    }
}

type R<T> = Result<T, String>;

#[tauri::command]
pub async fn windhawk_status() -> WindhawkStatus {
    imp::status()
}

#[tauri::command]
pub async fn windhawk_mods() -> Vec<WindhawkMod> {
    imp::mods()
}

#[tauri::command]
pub async fn windhawk_open() -> R<()> {
    imp::open()
}

/// Открыть сайт Windhawk, чтобы его поставить.
#[tauri::command]
pub async fn windhawk_site() -> R<()> {
    #[cfg(windows)]
    {
        return crate::system::imp::shell_execute("https://windhawk.net", "", "open", "", true);
    }
    #[allow(unreachable_code)]
    {
        let _: Value = Value::Null;
        Ok(())
    }
}
