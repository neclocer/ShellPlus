use serde_json::json;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub fn key(self) -> &'static str {
        match self {
            Corner::TopLeft => "tl",
            Corner::TopRight => "tr",
            Corner::BottomLeft => "bl",
            Corner::BottomRight => "br",
        }
    }
}

pub fn corner_at(x: f64, y: f64, mx: f64, my: f64, mw: f64, mh: f64, slop: f64) -> Option<Corner> {
    let left = x <= mx + slop;
    let right = x >= mx + mw - 1.0 - slop;
    let top = y <= my + slop;
    let bottom = y >= my + mh - 1.0 - slop;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(Corner::TopLeft),
        (_, true, true, _) => Some(Corner::TopRight),
        (true, _, _, true) => Some(Corner::BottomLeft),
        (_, true, _, true) => Some(Corner::BottomRight),
        _ => None,
    }
}

pub fn hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn local_minutes() -> u32 {
    #[cfg(windows)]
    unsafe {
        let t = windows::Win32::System::SystemInformation::GetLocalTime();
        t.wHour as u32 * 60 + t.wMinute as u32
    }
    #[cfg(not(windows))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        ((s / 60) % 1440) as u32
    }
}

fn run_builtin(app: &AppHandle, name: String) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = crate::actions::run(&app, crate::actions::Action::Builtin { name, arg: None }).await {
            let _ = app.emit("island://notify", json!({"kind": "error", "title": "Горячий угол", "body": e}));
        }
    });
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("auto".into())
        .spawn(move || {
            let mut in_corner: Option<(Corner, Instant, bool)> = None;
            let mut tick: u64 = 0;
            let mut auto_from: Option<(String, String)> = None;
            let mut last_time_fire: Option<(String, u32)> = None;
            let mut last_power: Option<(bool, Option<u8>)> = None;
            let mut low_warned = false;
            let mut mons: Vec<(f64, f64, f64, f64)> = vec![];
            loop {
                std::thread::sleep(Duration::from_millis(80));
                tick += 1;
                let (corners, delay, busy) = {
                    let st = app.state::<crate::AppState>();
                    let c = st.config.read();
                    (c.get("general", "hot_corners"), c.get("general", "hot_corner_delay_ms").as_u64().unwrap_or(250), st.fullscreen.lock().busy)
                };
                let any = corners.as_object().map(|o| o.values().any(|v| v.as_str().is_some_and(|s| !s.is_empty()))).unwrap_or(false);
                if any && (mons.is_empty() || tick % 60 == 0) {
                    mons = app
                        .available_monitors()
                        .map(|ms| ms.iter().map(|m| (m.position().x as f64, m.position().y as f64, m.size().width as f64, m.size().height as f64)).collect())
                        .unwrap_or_default();
                }
                if any && !busy && !crate::system::imp::mouse_left_down() {
                    if let Some(p) = crate::filewheel::cursor().map(|(x, y)| tauri::PhysicalPosition::new(x, y)) {
                        let hit = mons
                            .iter()
                            .find(|(x, y, w, h)| p.x >= *x && p.x < x + w && p.y >= *y && p.y < y + h)
                            .and_then(|(x, y, w, h)| corner_at(p.x, p.y, *x, *y, *w, *h, 1.0));
                        match (hit, in_corner) {
                            (Some(c), Some((pc, t, fired))) if c == pc => {
                                if !fired && t.elapsed() >= Duration::from_millis(delay) {
                                    in_corner = Some((c, t, true));
                                    if let Some(a) = corners[c.key()].as_str().filter(|s| !s.is_empty()) {
                                        run_builtin(&app, a.to_string());
                                    }
                                }
                            }
                            (Some(c), _) => in_corner = Some((c, Instant::now(), false)),
                            (None, _) => in_corner = None,
                        }
                    }
                } else if !any {
                    in_corner = None;
                }

                if tick % 25 == 0 {
                    let profiles = crate::profiles::list_full();
                    let fg = crate::system::foreground_exe_name().unwrap_or_default();
                    let active = crate::profiles::active();
                    let by_app = profiles.iter().find(|(_, v)| {
                        v["auto_apps"].as_array().map(|a| a.iter().any(|x| x.as_str().map(|s| s.trim().to_lowercase()) == Some(fg.clone()))).unwrap_or(false)
                    });
                    match (by_app, &auto_from) {
                        (Some((id, _)), None) if *id != active && !fg.is_empty() => {
                            tracing::info!("профиль {id}: включаю сам, открыта {fg}");
                            auto_from = Some((id.clone(), active.clone()));
                            let _ = crate::profiles::apply(&app, id);
                        }
                        (None, Some((id, prev))) => {
                            let running: Vec<String> = crate::winutil::list_windows()
                                .into_iter()
                                .filter_map(|w| std::path::Path::new(&w.exe).file_name().map(|s| s.to_string_lossy().to_lowercase()))
                                .collect();
                            let apps: Vec<String> = profiles
                                .iter()
                                .find(|(pid, _)| pid == id)
                                .and_then(|(_, v)| v["auto_apps"].as_array().cloned())
                                .unwrap_or_default()
                                .into_iter()
                                .filter_map(|x| x.as_str().map(|s| s.trim().to_lowercase()))
                                .collect();
                            if !apps.iter().any(|a| running.contains(a)) {
                                if !prev.is_empty() && crate::profiles::active() == *id {
                                    let _ = crate::profiles::apply(&app, prev);
                                }
                                auto_from = None;
                            }
                        }
                        _ => {}
                    }
                    let now = local_minutes();
                    for (id, v) in &profiles {
                        let Some(at) = v["auto_time"].as_str().and_then(hhmm) else { continue };
                        if at == now && last_time_fire.as_ref() != Some(&(id.clone(), now)) && *id != crate::profiles::active() {
                            last_time_fire = Some((id.clone(), now));
                            let _ = crate::profiles::apply(&app, id);
                        }
                    }
                }

                if tick % 60 == 3 {
                    let p = crate::system::imp::power_state();
                    if let Some(pct) = p.battery_percent {
                        let cur = (p.on_battery, Some(pct));
                        if let Some((was_bat, _)) = last_power {
                            if was_bat != p.on_battery {
                                let _ = app.emit(
                                    "island://notify",
                                    json!({"kind": "power", "icon": if p.on_battery { "Battery" } else { "BatteryCharging" }, "title": if p.on_battery { "Работа от батареи" } else { "Зарядка подключена" }, "body": format!("{pct}%")}),
                                );
                            }
                        }
                        if p.on_battery && pct <= 20 && !low_warned {
                            low_warned = true;
                            let _ = app.emit("island://notify", json!({"kind": "error", "icon": "Battery", "title": "Батарея садится", "body": format!("Осталось {pct}%")}));
                        }
                        if !p.on_battery || pct > 25 {
                            low_warned = false;
                        }
                        last_power = Some(cur);
                    }
                }
            }
        })
        .ok();
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners() {
        assert_eq!(corner_at(0.0, 0.0, 0.0, 0.0, 1920.0, 1080.0, 1.0), Some(Corner::TopLeft));
        assert_eq!(corner_at(1919.0, 1079.0, 0.0, 0.0, 1920.0, 1080.0, 1.0), Some(Corner::BottomRight));
        assert_eq!(corner_at(1920.0, 0.0, 1920.0, 0.0, 1280.0, 1024.0, 1.0), Some(Corner::TopLeft));
        assert_eq!(corner_at(500.0, 0.0, 0.0, 0.0, 1920.0, 1080.0, 1.0), None);
        assert_eq!(corner_at(0.0, 500.0, 0.0, 0.0, 1920.0, 1080.0, 1.0), None);
    }

    #[test]
    fn times() {
        assert_eq!(hhmm("07:30"), Some(450));
        assert_eq!(hhmm(" 23:59 "), Some(1439));
        assert_eq!(hhmm("24:00"), None);
        assert_eq!(hhmm("abc"), None);
    }
}
