use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type R<T> = Result<T, String>;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Ghost {
    pub kind: String,
    pub name: String,
    pub path: String,
    pub title: String,
    pub pid: u32,
    pub parent: String,
    pub at: i64,
    pub lived_ms: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Locker {
    pub pid: u32,
    pub name: String,
    pub path: String,
    pub service: String,
}

const MAX: usize = 300;
pub const FLASH_MS: u64 = 8000;
static EVENTS: Mutex<Vec<Ghost>> = Mutex::new(Vec::new());
static WATCHERS: AtomicI32 = AtomicI32::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn record(list: &mut Vec<Ghost>, g: Ghost) {
    list.insert(0, g);
    list.truncate(MAX);
}

pub fn is_flash(lived: Duration) -> bool {
    lived.as_millis() as u64 <= FLASH_MS
}

fn wanted(app: &AppHandle) -> bool {
    WATCHERS.load(Ordering::SeqCst) > 0 || app.state::<crate::AppState>().config.read().get("general", "ghost_always").as_bool().unwrap_or(false)
}

pub fn ensure(app: &AppHandle) {
    if !wanted(app) || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("ghost".into())
        .spawn(move || {
            use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
            let Ok(mut sys) = System::new() else {
                RUNNING.store(false, Ordering::SeqCst);
                return;
            };
            let kind = ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::OnlyIfNotSet);
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
            let mut procs: HashMap<u32, (Instant, String, String, String)> = sys
                .processes()
                .iter()
                .map(|(pid, p)| (pid.as_u32(), (Instant::now() - Duration::from_secs(3600), p.name().to_string_lossy().to_string(), p.exe().map(|e| e.display().to_string()).unwrap_or_default(), String::new())))
                .collect();
            let mut wins: HashMap<isize, (Instant, String, String, u32)> = crate::winutil::list_windows().into_iter().map(|w| (w.hwnd, (Instant::now() - Duration::from_secs(3600), w.title, w.exe, 0))).collect();
            tracing::info!("слежу за мелькающими окнами и процессами");
            loop {
                std::thread::sleep(Duration::from_millis(200));
                if !wanted(&app) {
                    RUNNING.store(false, Ordering::SeqCst);
                    return;
                }
                sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
                let now: HashMap<u32, (String, String, String)> = sys
                    .processes()
                    .iter()
                    .map(|(pid, p)| {
                        let parent = p.parent().and_then(|pp| sys.process(pp)).map(|pp| pp.name().to_string_lossy().to_string()).unwrap_or_default();
                        (pid.as_u32(), (p.name().to_string_lossy().to_string(), p.exe().map(|e| e.display().to_string()).unwrap_or_default(), parent))
                    })
                    .collect();
                let mut new_events = vec![];
                for (pid, (name, exe, parent)) in &now {
                    procs.entry(*pid).or_insert_with(|| (Instant::now(), name.clone(), exe.clone(), parent.clone()));
                }
                procs.retain(|pid, (t, name, exe, parent)| {
                    if now.contains_key(pid) {
                        return true;
                    }
                    if is_flash(t.elapsed()) {
                        new_events.push(Ghost { kind: "process".into(), name: name.clone(), path: exe.clone(), title: String::new(), pid: *pid, parent: parent.clone(), at: crate::media::now_ms(), lived_ms: t.elapsed().as_millis() as u64 });
                    }
                    false
                });
                let ws = crate::winutil::list_windows();
                for w in &ws {
                    wins.entry(w.hwnd).or_insert_with(|| (Instant::now(), w.title.clone(), w.exe.clone(), crate::system::imp::window_pid(w.hwnd)));
                }
                let alive: std::collections::HashSet<isize> = ws.iter().map(|w| w.hwnd).collect();
                wins.retain(|h, (t, title, exe, pid)| {
                    if alive.contains(h) {
                        return true;
                    }
                    if is_flash(t.elapsed()) {
                        let name = std::path::Path::new(exe.as_str()).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        new_events.push(Ghost { kind: "window".into(), name, path: exe.clone(), title: title.clone(), pid: *pid, parent: String::new(), at: crate::media::now_ms(), lived_ms: t.elapsed().as_millis() as u64 });
                    }
                    false
                });
                if !new_events.is_empty() {
                    let mut g = EVENTS.lock();
                    for e in new_events {
                        let _ = app.emit_to("ghost", "ghost://event", &e);
                        record(&mut g, e);
                    }
                }
            }
        })
        .ok();
}

#[tauri::command]
pub async fn ghost_list() -> Vec<Ghost> {
    EVENTS.lock().clone()
}

#[tauri::command]
pub async fn ghost_clear() {
    EVENTS.lock().clear();
}

#[tauri::command]
pub async fn ghost_watch(app: AppHandle, on: bool) {
    if on {
        WATCHERS.fetch_add(1, Ordering::SeqCst);
    } else if WATCHERS.fetch_sub(1, Ordering::SeqCst) <= 0 {
        WATCHERS.store(0, Ordering::SeqCst);
    }
    ensure(&app);
}

#[tauri::command]
pub async fn file_lockers(path: String) -> R<Vec<Locker>> {
    tauri::async_runtime::spawn_blocking(move || imp::lockers(&path)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn process_kill(pid: u32) -> R<()> {
    if pid == std::process::id() || pid <= 4 {
        return Err("Этот процесс завершать нельзя".into());
    }
    tauri::async_runtime::spawn_blocking(move || imp::kill(pid)).await.map_err(|e| e.to_string())?
}

#[cfg(windows)]
mod imp {
    use super::Locker;
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, WIN32_ERROR};
    use windows::Win32::System::RestartManager::*;
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    pub fn lockers(path: &str) -> Result<Vec<Locker>, String> {
        unsafe {
            let mut session = 0u32;
            let mut key = [0u16; (CCH_RM_SESSION_KEY + 1) as usize];
            let r = RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr()));
            if r != WIN32_ERROR(0) {
                return Err(format!("Restart Manager: {}", r.0));
            }
            let res = (|| {
                let h = HSTRING::from(path);
                let files = [PCWSTR(h.as_ptr())];
                let r = RmRegisterResources(session, Some(&files), None, None);
                if r != WIN32_ERROR(0) {
                    return Err(format!("Не получилось проверить файл: {}", r.0));
                }
                let mut needed = 0u32;
                let mut count = 0u32;
                let mut reasons = 0u32;
                let r = RmGetList(session, &mut needed, &mut count, None, &mut reasons);
                if r == WIN32_ERROR(0) && needed == 0 {
                    return Ok(vec![]);
                }
                if r != ERROR_MORE_DATA && r != WIN32_ERROR(0) {
                    return Err(format!("Restart Manager: {}", r.0));
                }
                let mut buf = vec![RM_PROCESS_INFO::default(); needed as usize + 4];
                count = buf.len() as u32;
                let r = RmGetList(session, &mut needed, &mut count, Some(buf.as_mut_ptr()), &mut reasons);
                if r != WIN32_ERROR(0) {
                    return Err(format!("Restart Manager: {}", r.0));
                }
                Ok(buf
                    .into_iter()
                    .take(count as usize)
                    .map(|p| {
                        let name = String::from_utf16_lossy(&p.strAppName).trim_end_matches('\0').to_string();
                        let service = String::from_utf16_lossy(&p.strServiceShortName).trim_end_matches('\0').to_string();
                        let pid = p.Process.dwProcessId;
                        Locker { pid, path: crate::system::imp::process_exe(pid).unwrap_or_default(), name, service }
                    })
                    .collect())
            })();
            let _ = RmEndSession(session);
            res
        }
    }

    pub fn kill(pid: u32) -> Result<(), String> {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, false, pid).map_err(|e| format!("Нет доступа: {e}"))?;
            let r = TerminateProcess(h, 1).map_err(|e| e.to_string());
            let _ = CloseHandle(h);
            r
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn lockers(_p: &str) -> Result<Vec<super::Locker>, String> {
        Ok(vec![])
    }
    pub fn kill(_pid: u32) -> Result<(), String> {
        Err("Только в Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flash_window() {
        assert!(is_flash(Duration::from_millis(300)));
        assert!(!is_flash(Duration::from_secs(60)));
        let mut v = vec![];
        for i in 0..400 {
            record(&mut v, Ghost { kind: "process".into(), name: format!("p{i}"), path: String::new(), title: String::new(), pid: i, parent: String::new(), at: i as i64, lived_ms: 10 });
        }
        assert_eq!(v.len(), MAX);
        assert_eq!(v[0].name, "p399");
    }
}
