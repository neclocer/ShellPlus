use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub max: bool,
}

static SAVED: Mutex<Option<HashMap<String, Place>>> = Mutex::new(None);

fn path() -> std::path::PathBuf {
    crate::config::data_dir().join("window_places.json")
}

fn load() -> HashMap<String, Place> {
    std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn with<T>(f: impl FnOnce(&mut HashMap<String, Place>) -> T) -> T {
    let mut g = SAVED.lock();
    f(g.get_or_insert_with(load))
}

pub fn key(exe: &str, sig: &str) -> String {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    format!("{name}|{sig}")
}

pub fn monitors_sig(mons: &[(i32, i32, i32, i32)]) -> String {
    let mut v: Vec<String> = mons.iter().map(|(x, y, w, h)| format!("{x},{y},{w}x{h}")).collect();
    v.sort();
    v.join(";")
}

pub fn visible_on(p: &Place, mons: &[(i32, i32, i32, i32)]) -> bool {
    mons.iter().any(|(x, y, w, h)| {
        let ix = (p.x + p.w).min(x + w) - p.x.max(*x);
        let iy = (p.y + p.h).min(y + h) - p.y.max(*y);
        ix >= 120 && iy >= 60
    })
}

pub fn centered(p: &Place, work: (i32, i32, i32, i32)) -> Place {
    let w = p.w.min(work.2);
    let h = p.h.min(work.3);
    Place { x: work.0 + (work.2 - w) / 2, y: work.1 + (work.3 - h) / 2, w, h, max: false }
}

#[cfg(windows)]
mod imp {
    use super::Place;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows_core::BOOL;

    pub fn monitors() -> Vec<((i32, i32, i32, i32), (i32, i32, i32, i32))> {
        unsafe extern "system" fn cb(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if unsafe { GetMonitorInfoW(m, &mut mi) }.as_bool() {
                let r = mi.rcMonitor;
                let w = mi.rcWork;
                unsafe { (*(lp.0 as *mut Vec<((i32, i32, i32, i32), (i32, i32, i32, i32))>)).push(((r.left, r.top, r.right - r.left, r.bottom - r.top), (w.left, w.top, w.right - w.left, w.bottom - w.top))) };
            }
            BOOL(1)
        }
        let mut v = vec![];
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize));
        }
        v
    }

    pub fn get(h: isize) -> Option<Place> {
        unsafe {
            let hw = HWND(h as *mut _);
            if IsIconic(hw).as_bool() {
                return None;
            }
            let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(hw, &mut wp).ok()?;
            let r = wp.rcNormalPosition;
            Some(Place { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, max: wp.showCmd == SW_SHOWMAXIMIZED.0 as u32 })
        }
    }

    pub fn set(h: isize, p: &Place) {
        unsafe {
            let hw = HWND(h as *mut _);
            let style = GetWindowLongW(hw, GWL_STYLE) as u32;
            if style & WS_THICKFRAME.0 == 0 {
                return;
            }
            let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            if GetWindowPlacement(hw, &mut wp).is_err() {
                return;
            }
            wp.rcNormalPosition = RECT { left: p.x, top: p.y, right: p.x + p.w, bottom: p.y + p.h };
            wp.showCmd = if p.max { SW_SHOWMAXIMIZED.0 as u32 } else { SW_SHOWNORMAL.0 as u32 };
            wp.ptMinPosition = POINT { x: -1, y: -1 };
            let _ = SetWindowPlacement(hw, &wp);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Place;
    pub fn monitors() -> Vec<((i32, i32, i32, i32), (i32, i32, i32, i32))> {
        vec![]
    }
    pub fn get(_h: isize) -> Option<Place> {
        None
    }
    pub fn set(_h: isize, _p: &Place) {}
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("window-keeper".into())
        .spawn(move || {
            let mut known: HashSet<isize> = crate::winutil::list_windows().into_iter().map(|w| w.hwnd).collect();
            let mut dirty = false;
            let mut tick = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(700));
                tick = tick.wrapping_add(1);
                let (on, exclude) = {
                    let st = app.state::<crate::AppState>();
                    let c = st.config.read();
                    let ex: Vec<String> = c.get("general", "keeper_exclude").as_array().cloned().unwrap_or_default().into_iter().filter_map(|v| v.as_str().map(|s| s.trim().to_lowercase())).collect();
                    (c.get("general", "window_keeper").as_bool().unwrap_or(false), ex)
                };
                if !on {
                    known = crate::winutil::list_windows().into_iter().map(|w| w.hwnd).collect();
                    std::thread::sleep(Duration::from_millis(1500));
                    continue;
                }
                let mons = imp::monitors();
                let screens: Vec<(i32, i32, i32, i32)> = mons.iter().map(|m| m.0).collect();
                let sig = monitors_sig(&screens);
                let me = std::process::id();
                let wins = crate::winutil::list_windows();
                let mut seen_exe: HashSet<String> = HashSet::new();
                for w in &wins {
                    if w.exe.is_empty() || crate::system::imp::window_pid(w.hwnd) == me {
                        continue;
                    }
                    let name = std::path::Path::new(&w.exe).file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                    if exclude.iter().any(|e| *e == name || format!("{e}.exe") == name) || name == "explorer.exe" && w.title.is_empty() {
                        continue;
                    }
                    let k = key(&w.exe, &sig);
                    let first_of_exe = seen_exe.insert(name.clone());
                    if !known.contains(&w.hwnd) {
                        known.insert(w.hwnd);
                        let others = wins.iter().filter(|x| x.hwnd != w.hwnd && x.exe.eq_ignore_ascii_case(&w.exe)).count();
                        if others == 0 {
                            if let Some(p) = with(|m| m.get(&k).copied()) {
                                let p = if visible_on(&p, &screens) { p } else { mons.first().map(|m| centered(&p, m.1)).unwrap_or(p) };
                                imp::set(w.hwnd, &p);
                                continue;
                            } else if let Some(cur) = imp::get(w.hwnd) {
                                if !visible_on(&cur, &screens) {
                                    if let Some(m) = mons.first() {
                                        imp::set(w.hwnd, &centered(&cur, m.1));
                                    }
                                }
                            }
                        }
                    }
                    if first_of_exe {
                        if let Some(p) = imp::get(w.hwnd) {
                            if p.w > 80 && p.h > 60 && with(|m| m.get(&k) != Some(&p)) {
                                with(|m| m.insert(k, p));
                                dirty = true;
                            }
                        }
                    }
                }
                let alive: HashSet<isize> = wins.iter().map(|w| w.hwnd).collect();
                known.retain(|h| alive.contains(h));
                if dirty && tick % 8 == 0 {
                    dirty = false;
                    let text = with(|m| serde_json::to_string(m).unwrap_or_default());
                    let _ = crate::config::write_atomic(&path(), &text);
                }
            }
        })
        .ok();
}

#[tauri::command]
pub async fn keeper_list() -> Vec<String> {
    let mut v: Vec<String> = with(|m| m.keys().map(|k| k.split('|').next().unwrap_or("").to_string()).collect());
    v.sort();
    v.dedup();
    v
}

#[tauri::command]
pub async fn keeper_forget(exe: Option<String>) {
    with(|m| match &exe {
        Some(e) => m.retain(|k, _| !k.starts_with(&format!("{}|", e.to_lowercase()))),
        None => m.clear(),
    });
    let text = with(|m| serde_json::to_string(m).unwrap_or_default());
    let _ = crate::config::write_atomic(&path(), &text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_sig() {
        assert_eq!(key("C:\\Apps\\Code.EXE", "s"), "code.exe|s");
        let a = monitors_sig(&[(1920, 0, 1280, 1024), (0, 0, 1920, 1080)]);
        let b = monitors_sig(&[(0, 0, 1920, 1080), (1920, 0, 1280, 1024)]);
        assert_eq!(a, b);
    }

    #[test]
    fn visibility_and_centering() {
        let mons = [(0, 0, 1920, 1080)];
        let p = Place { x: 100, y: 100, w: 800, h: 600, max: false };
        assert!(visible_on(&p, &mons));
        let off = Place { x: 2500, y: 100, w: 800, h: 600, max: false };
        assert!(!visible_on(&off, &mons));
        let c = centered(&off, (0, 0, 1920, 1040));
        assert_eq!((c.x, c.y), (560, 220));
    }
}
