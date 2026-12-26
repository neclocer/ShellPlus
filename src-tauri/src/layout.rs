type R<T> = Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rc {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub fn compute(kind: &str, wa: Rc, cur: Rc, gap: i32) -> Option<Rc> {
    let g = gap.max(0);
    let (x, y, w, h) = (wa.x + g, wa.y + g, wa.w - g * 2, wa.h - g * 2);
    let half_w = (w - g) / 2;
    let half_h = (h - g) / 2;
    let third = (w - g * 2) / 3;
    let r = |x, y, w, h| Some(Rc { x, y, w, h });
    match kind {
        "left" => r(x, y, half_w, h),
        "right" => r(x + w - half_w, y, half_w, h),
        "top" => r(x, y, w, half_h),
        "bottom" => r(x, y + h - half_h, w, half_h),
        "tl" => r(x, y, half_w, half_h),
        "tr" => r(x + w - half_w, y, half_w, half_h),
        "bl" => r(x, y + h - half_h, half_w, half_h),
        "br" => r(x + w - half_w, y + h - half_h, half_w, half_h),
        "left_third" => r(x, y, third, h),
        "center_third" => r(x + third + g, y, third, h),
        "right_third" => r(x + w - third, y, third, h),
        "left_two_thirds" => r(x, y, third * 2 + g, h),
        "right_two_thirds" => r(x + w - third * 2 - g, y, third * 2 + g, h),
        "center" => {
            let cw = cur.w.min(w);
            let ch = cur.h.min(h);
            r(x + (w - cw) / 2, y + (h - ch) / 2, cw, ch)
        }
        "almost" => {
            let cw = w * 9 / 10;
            let ch = h * 9 / 10;
            r(x + (w - cw) / 2, y + (h - ch) / 2, cw, ch)
        }
        _ => None,
    }
}

pub fn move_to(from: Rc, to: Rc, cur: Rc) -> Rc {
    let fx = (cur.x - from.x) as f64 / from.w.max(1) as f64;
    let fy = (cur.y - from.y) as f64 / from.h.max(1) as f64;
    let w = cur.w.min(to.w);
    let h = cur.h.min(to.h);
    let x = (to.x as f64 + fx * to.w as f64).round() as i32;
    let y = (to.y as f64 + fy * to.h as f64).round() as i32;
    Rc { x: x.clamp(to.x, to.x + to.w - w), y: y.clamp(to.y, to.y + to.h - h), w, h }
}

#[cfg(windows)]
mod imp {
    use super::{compute, move_to, Rc, R};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows_core::BOOL;

    fn rc(r: RECT) -> Rc {
        Rc { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }

    fn work_area(m: HMONITOR) -> Option<Rc> {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(m, &mut mi).as_bool().then(|| rc(mi.rcWork)) }
    }

    fn monitors() -> Vec<HMONITOR> {
        unsafe extern "system" fn cb(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
            unsafe { (*(lp.0 as *mut Vec<HMONITOR>)).push(m) };
            BOOL(1)
        }
        let mut v: Vec<HMONITOR> = vec![];
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut v as *mut _ as isize));
        }
        v
    }

    pub fn apply(hwnd: isize, kind: &str, gap: i32) -> R<()> {
        let h = HWND(hwnd as *mut _);
        if h.0.is_null() {
            return Err("Нет окна, которое можно передвинуть".into());
        }
        unsafe {
            let class = {
                let mut buf = [0u16; 64];
                let n = GetClassNameW(h, &mut buf);
                String::from_utf16_lossy(&buf[..n.max(0) as usize])
            };
            if class == "Progman" || class == "WorkerW" || class == "Shell_TrayWnd" {
                return Err("Это рабочий стол, его не передвинуть".into());
            }
            if kind == "maximize" {
                let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                return Ok(());
            }
            let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
            let wa = work_area(mon).ok_or("Монитор не найден")?;
            if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let mut wr = RECT::default();
            GetWindowRect(h, &mut wr).map_err(|e| e.to_string())?;
            let mut fr = RECT::default();
            let has_frame = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut fr as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_ok();
            let (dl, dt, dr, db) = if has_frame { (fr.left - wr.left, fr.top - wr.top, wr.right - fr.right, wr.bottom - fr.bottom) } else { (0, 0, 0, 0) };
            let cur = rc(if has_frame { fr } else { wr });
            let target = if kind == "next_monitor" {
                let ms = monitors();
                if ms.len() < 2 {
                    return Err("Второй монитор не найден".into());
                }
                let i = ms.iter().position(|m| m.0 == mon.0).unwrap_or(0);
                let to = work_area(ms[(i + 1) % ms.len()]).ok_or("Монитор не найден")?;
                move_to(wa, to, cur)
            } else {
                compute(kind, wa, cur, gap).ok_or("Неизвестная раскладка")?
            };
            SetWindowPos(h, None, target.x - dl, target.y - dt, target.w + dl + dr, target.h + dt + db, SWP_NOZORDER | SWP_NOACTIVATE).map_err(|e| e.to_string())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn apply(_h: isize, _k: &str, _g: i32) -> super::R<()> {
        Err("Только в Windows".into())
    }
}

pub fn snap_foreground(app: &tauri::AppHandle, kind: &str) -> R<()> {
    use tauri::Manager;
    let mut h = crate::system::imp::foreground_hwnd();
    if h == 0 || crate::system::imp::window_pid(h) == std::process::id() {
        h = app.state::<crate::AppState>().prev_foreground.load(std::sync::atomic::Ordering::SeqCst);
    }
    let gap = app.state::<crate::AppState>().config.read().get("general", "snap_gap").as_i64().unwrap_or(8) as i32;
    imp::apply(h, kind, gap)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WA: Rc = Rc { x: 0, y: 0, w: 1920, h: 1040 };
    const CUR: Rc = Rc { x: 100, y: 100, w: 800, h: 600 };

    #[test]
    fn halves_and_quarters() {
        assert_eq!(compute("left", WA, CUR, 0), Some(Rc { x: 0, y: 0, w: 960, h: 1040 }));
        assert_eq!(compute("right", WA, CUR, 0), Some(Rc { x: 960, y: 0, w: 960, h: 1040 }));
        assert_eq!(compute("br", WA, CUR, 0), Some(Rc { x: 960, y: 520, w: 960, h: 520 }));
        let l = compute("left", WA, CUR, 8).unwrap();
        let r = compute("right", WA, CUR, 8).unwrap();
        assert_eq!(l.x, 8);
        assert_eq!(r.x + r.w, 1920 - 8);
        assert!(r.x - (l.x + l.w) >= 8);
    }

    #[test]
    fn thirds_cover_width() {
        let a = compute("left_third", WA, CUR, 0).unwrap();
        let b = compute("center_third", WA, CUR, 0).unwrap();
        let c = compute("right_third", WA, CUR, 0).unwrap();
        assert_eq!(a.w, 640);
        assert_eq!(b.x, 640);
        assert_eq!(c.x + c.w, 1920);
        let two = compute("left_two_thirds", WA, CUR, 0).unwrap();
        assert_eq!(two.w, 1280);
    }

    #[test]
    fn center_keeps_size() {
        let c = compute("center", WA, CUR, 0).unwrap();
        assert_eq!((c.w, c.h), (800, 600));
        assert_eq!(c.x, 560);
        assert!(compute("nope", WA, CUR, 0).is_none());
    }

    #[test]
    fn move_between_monitors() {
        let to = Rc { x: 1920, y: 0, w: 1280, h: 1000 };
        let m = move_to(WA, to, CUR);
        assert!(m.x >= 1920 && m.x + m.w <= 3200);
        assert_eq!((m.w, m.h), (800, 600));
    }
}
