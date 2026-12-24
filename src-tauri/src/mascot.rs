//! Маскот: маленький персонаж поверх окон. Ядро ведёт «физику» (ходьба по панели задач
//! и по верхним краям окон, падение, перетаскивание мышью, выглядывание из-за края),
//! двигает окно и сообщает интерфейсу состояние, а интерфейс только рисует анимацию.

use crate::{winutil, AppState};
use parking_lot::Mutex;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

/// Размер окна маскота в логических пикселях при масштабе 1.
const BASE_W: f64 = 180.0;
const BASE_H: f64 = 220.0;

static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Idle,
    Walk,
    Sit,
    Fall,
    Drag,
    Peek,
    Dance,
    Sleep,
}

#[derive(Default)]
pub struct MascotCtl {
    /// Команды из интерфейса: "drag_start", "drag_end", "jump", "sit".
    pub inbox: Mutex<Vec<String>>,
}

#[derive(Serialize, Clone)]
struct StateMsg {
    mood: Mood,
    dir: i8,
    /// Стоит на окне, а не на панели задач.
    on_window: bool,
    /// Для выглядывания: с какой стороны экрана.
    edge: i8,
}

fn ctl(app: &AppHandle) -> Arc<MascotCtl> {
    app.state::<AppState>().ext.mascot.clone()
}

fn cfg_f(app: &AppHandle, key: &str, def: f64) -> f64 {
    app.state::<AppState>().config.read().get("mascot", key).as_f64().unwrap_or(def)
}

fn cfg_b(app: &AppHandle, key: &str) -> bool {
    app.state::<AppState>().config.read().get_bool("mascot", key)
}

pub fn apply(app: &AppHandle) {
    let on = cfg_b(app, "enabled");
    if on {
        let scale = cfg_f(app, "scale", 1.0).clamp(0.5, 2.5);
        let (w, h) = (BASE_W * scale, BASE_H * scale);
        match app.get_webview_window("mascot") {
            Some(win) => {
                let _ = win.set_size(tauri::LogicalSize::new(w, h));
            }
            None => {
                let res = WebviewWindowBuilder::new(app, "mascot", WebviewUrl::App("index.html".into()))
                    .title("ShellPlus — маскот")
                    .transparent(true)
                    .decorations(false)
                    .shadow(false)
                    .resizable(false)
                    .skip_taskbar(true)
                    .always_on_top(true)
                    .focusable(false)
                    .visible(false)
                    .inner_size(w, h)
                    .build();
                match res {
                    Ok(win) => {
                        let _ = win.set_ignore_cursor_events(true);
                    }
                    Err(e) => tracing::warn!("маскот: {e}"),
                }
            }
        }
        start(app);
    } else if let Some(w) = app.get_webview_window("mascot") {
        let _ = w.destroy();
    }
}

pub fn command(app: &AppHandle, cmd: String) {
    ctl(app).inbox.lock().push(cmd);
}

/// Простой генератор случайных чисел, чтобы не тянуть отдельную библиотеку.
struct Rng(u64);
impl Rng {
    fn new() -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
        Rng(t | 1)
    }
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
}

/// Пол под ногами: верхний край ближайшего окна под точкой или низ рабочей области.
/// Возвращает (y пола, hwnd окна или 0, левый и правый край опоры).
fn floor_at(cx: f64, feet: f64, work: (f64, f64, f64, f64), climb: bool) -> (f64, isize, f64, f64) {
    let (wl, wt, wr, wb) = work;
    if climb {
        let mut best: Option<(f64, isize, f64, f64)> = None;
        for (h, r) in winutil::window_rects() {
            let (l, t, rr) = (r.left as f64, r.top as f64, r.right as f64);
            // Развёрнутые и слишком высокие окна пропускаем: на них стоять неинтересно.
            if t <= wt + 30.0 || t >= wb - 40.0 || rr - l < 160.0 {
                continue;
            }
            if cx > l + 20.0 && cx < rr - 20.0 && t >= feet - 4.0 && best.is_none_or(|b| t < b.0) {
                best = Some((t, h, l, rr));
            }
        }
        if let Some(b) = best {
            return b;
        }
    }
    (wb, 0, wl, wr)
}

fn start(app: &AppHandle) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("mascot".into())
        .spawn(move || {
            run(&app);
            RUNNING.store(false, Ordering::SeqCst);
        })
        .expect("mascot thread");
}

fn run(app: &AppHandle) {
    let mut rng = Rng::new();
    let mut x = f64::NAN; // центр по горизонтали, физические пиксели
    let mut feet = f64::NAN; // низ персонажа
    let mut vx = 0.0f64;
    let mut vy = 0.0f64;
    let mut dir: i8 = 1;
    let mut mood = Mood::Fall;
    let mut until = Instant::now();
    let mut stand: (isize, f64) = (0, 0.0); // окно, на котором стоим, и его верх
    let mut edge: i8 = 0;
    let mut grab = (0.0f64, 0.0f64);
    let mut drag_hist: Vec<(Instant, f64, f64)> = vec![];
    let mut sent: Option<(Mood, i8, bool, i8)> = None;
    let mut last = Instant::now();
    let mut hidden_fs = false;
    let mut last_size = (0u32, 0u32);
    loop {
        let Some(win) = app.get_webview_window("mascot") else { return };
        let active = matches!(mood, Mood::Walk | Mood::Fall | Mood::Drag | Mood::Peek);
        let fps = if active { cfg_f(app, "fps_active", 30.0) } else { cfg_f(app, "fps_idle", 10.0) }.clamp(5.0, 60.0);
        std::thread::sleep(Duration::from_secs_f64(1.0 / fps));
        let now = Instant::now();
        let dt = (now - last).as_secs_f64().min(0.1);
        last = now;

        // В играх и полноэкранном видео маскот прячется.
        let busy = app.state::<AppState>().fullscreen.lock().busy;
        if busy != hidden_fs {
            hidden_fs = busy;
            if busy {
                let _ = win.hide();
            } else {
                let _ = win.show();
            }
        }
        if busy {
            continue;
        }

        let Ok(Some(mon)) = win.current_monitor().or_else(|_| app.primary_monitor()) else { continue };
        let wa = mon.work_area();
        let work = (wa.position.x as f64, wa.position.y as f64, (wa.position.x + wa.size.width as i32) as f64, (wa.position.y + wa.size.height as i32) as f64);
        let sf = win.scale_factor().unwrap_or(1.0);
        let scale = cfg_f(app, "scale", 1.0).clamp(0.5, 2.5);
        let (ww, wh) = (BASE_W * scale * sf, BASE_H * scale * sf);
        let speed = 70.0 * cfg_f(app, "walk_speed", 1.0).clamp(0.2, 4.0) * scale * sf;
        let climb = cfg_b(app, "climb_windows");
        let peek = cfg_b(app, "peek");
        if x.is_nan() {
            x = work.0 + (work.2 - work.0) * rng.range(0.2, 0.8);
            feet = work.1 + 40.0;
        }

        // Команды из интерфейса.
        let cmds: Vec<String> = std::mem::take(&mut *ctl(app).inbox.lock());
        for c in cmds {
            match c.as_str() {
                "drag_start" => {
                    if let Ok(cur) = app.cursor_position() {
                        grab = (cur.x - x, cur.y - feet);
                    }
                    drag_hist.clear();
                    mood = Mood::Drag;
                }
                "drag_end" if mood == Mood::Drag => {
                    // Бросок: скорость по последним точкам.
                    if let (Some(a), Some(b)) = (drag_hist.first(), drag_hist.last()) {
                        let t = (b.0 - a.0).as_secs_f64().max(0.016);
                        vx = ((b.1 - a.1) / t).clamp(-2500.0, 2500.0);
                        vy = ((b.2 - a.2) / t).clamp(-2500.0, 1500.0);
                    }
                    mood = Mood::Fall;
                }
                "jump" if !matches!(mood, Mood::Fall | Mood::Drag) => {
                    vy = -700.0 * sf;
                    vx = 0.0;
                    mood = Mood::Fall;
                }
                "sit" => {
                    mood = Mood::Sit;
                    until = now + Duration::from_secs(20);
                }
                _ => {}
            }
        }

        match mood {
            Mood::Drag => {
                if let Ok(cur) = app.cursor_position() {
                    x = cur.x - grab.0;
                    feet = cur.y - grab.1;
                    drag_hist.push((now, x, feet));
                    if drag_hist.len() > 5 {
                        drag_hist.remove(0);
                    }
                }
                #[cfg(windows)]
                {
                    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
                    if unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000 == 0 {
                        ctl(app).inbox.lock().push("drag_end".into());
                    }
                }
            }
            Mood::Fall => {
                vy += 2600.0 * sf * dt;
                let nx = x + vx * dt;
                let nf = feet + vy * dt;
                let (fl, h, _, _) = floor_at(nx, feet, work, climb);
                x = nx.clamp(work.0 + ww * 0.3, work.2 - ww * 0.3);
                if vx != 0.0 && (x <= work.0 + ww * 0.3 || x >= work.2 - ww * 0.3) {
                    vx = -vx * 0.4;
                }
                if vy > 0.0 && nf >= fl {
                    feet = fl;
                    vy = 0.0;
                    vx = 0.0;
                    stand = (h, fl);
                    mood = Mood::Idle;
                    until = now + Duration::from_secs_f64(rng.range(1.0, 3.0));
                } else {
                    feet = nf;
                }
            }
            _ => {
                // Стоим: держимся за окно, на котором стоим, или падаем, если его убрали.
                if stand.0 != 0 {
                    let rects = winutil::window_rects();
                    match rects.iter().find(|(h, _)| *h == stand.0) {
                        Some((_, r)) if (r.left as f64) < x && x < r.right as f64 => {
                            let t = r.top as f64;
                            feet = t;
                            stand.1 = t;
                        }
                        _ => {
                            stand = (0, 0.0);
                            mood = Mood::Fall;
                            vy = 0.0;
                        }
                    }
                } else if (feet - work.3).abs() > 1.0 {
                    feet = work.3;
                }
                if mood != Mood::Fall {
                    let playing = app.state::<AppState>().media.state.lock().playing;
                    if mood == Mood::Walk || mood == Mood::Peek {
                        x += dir as f64 * speed * dt;
                        let (_, _, l, r) = if stand.0 != 0 {
                            let rr = winutil::window_rects().into_iter().find(|(h, _)| *h == stand.0).map(|(_, r)| r);
                            rr.map(|r| (0.0, 0, r.left as f64, r.right as f64)).unwrap_or((0.0, 0, work.0, work.2))
                        } else {
                            (0.0, 0, work.0, work.2)
                        };
                        if mood == Mood::Peek {
                            // Дошёл до края экрана: прячется наполовину и выглядывает.
                            let target = if edge < 0 { work.0 } else { work.2 };
                            if (dir < 0 && x <= target) || (dir > 0 && x >= target) {
                                x = target;
                                mood = Mood::Idle;
                                until = now + Duration::from_secs_f64(rng.range(4.0, 8.0));
                                dir = -dir;
                            }
                        } else if x < l + ww * 0.25 || x > r - ww * 0.25 {
                            if stand.0 != 0 && rng.next() < 0.5 {
                                // Спрыгивает с окна.
                                mood = Mood::Fall;
                                vx = dir as f64 * speed;
                                vy = -300.0 * sf;
                                stand = (0, 0.0);
                            } else {
                                dir = -dir;
                                x = x.clamp(l + ww * 0.25, r - ww * 0.25);
                            }
                        }
                    }
                    if now >= until && mood != Mood::Fall {
                        let roll = rng.next();
                        let (m, secs) = if playing && roll < 0.35 {
                            (Mood::Dance, rng.range(6.0, 14.0))
                        } else if roll < 0.5 {
                            dir = if rng.next() < 0.5 { -1 } else { 1 };
                            (Mood::Walk, rng.range(2.0, 6.0))
                        } else if roll < 0.62 && peek && stand.0 == 0 {
                            edge = if x - work.0 < work.2 - x { -1 } else { 1 };
                            dir = edge;
                            (Mood::Peek, 30.0)
                        } else if roll < 0.75 {
                            (Mood::Sit, rng.range(5.0, 15.0))
                        } else if roll < 0.8 {
                            (Mood::Sleep, rng.range(10.0, 25.0))
                        } else {
                            (Mood::Idle, rng.range(2.0, 6.0))
                        };
                        // Если стоял у края, сначала возвращается в экран.
                        if (x <= work.0 + 1.0 || x >= work.2 - 1.0) && m != Mood::Walk {
                            dir = if x <= work.0 + 1.0 { 1 } else { -1 };
                            mood = Mood::Walk;
                            until = now + Duration::from_secs_f64(1.5);
                        } else {
                            mood = m;
                            until = now + Duration::from_secs_f64(secs);
                        }
                    }
                }
            }
        }

        let px = (x - ww / 2.0).round() as i32;
        let py = (feet - wh).round() as i32;
        let _ = win.set_position(PhysicalPosition::new(px, py));
        let size = (ww.round() as u32, wh.round() as u32);
        if size != last_size {
            last_size = size;
            let _ = win.set_size(PhysicalSize::new(size.0, size.1));
        }
        let key = (mood, dir, stand.0 != 0, edge);
        if sent != Some(key) {
            sent = Some(key);
            let _ = app.emit_to("mascot", "mascot://state", StateMsg { mood, dir, on_window: stand.0 != 0, edge });
        }
    }
}
