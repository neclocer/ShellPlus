//! Скриншоты (с редактором пометок и загрузкой на свой сервер) и история буфера обмена.

use crate::config::data_dir;
use crate::AppState;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

type R<T> = Result<T, String>;

// =============== Скриншоты ===============

#[derive(Debug, Clone, Serialize, Default)]
pub struct ShotMeta {
    pub path: String,
    pub mode: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    /// Окна для «снимка окна»: [x, y, w, h] в пикселях снимка.
    pub windows: Vec<[i32; 4]>,
    pub stamp: i64,
}

#[derive(Default)]
pub struct ToolsState {
    pub shot: parking_lot::Mutex<Option<ShotMeta>>,
    pub clip: parking_lot::Mutex<Vec<ClipItem>>,
    /// Номер буфера после нашей собственной записи — её не сохраняем в историю.
    pub clip_own_seq: AtomicU32,
}

pub async fn start_screenshot(app: &AppHandle, mode: &str) -> R<()> {
    let cur = app.cursor_position().map_err(|e| e.to_string())?;
    let (cx, cy) = (cur.x as i32, cur.y as i32);
    let mode = mode.to_string();
    // Сначала снимок (до того как появится наше окно), потом окно редактора.
    let meta = tauri::async_runtime::spawn_blocking(move || -> R<ShotMeta> {
        let mon = xcap::Monitor::from_point(cx, cy).map_err(|e| format!("Монитор не найден: {e}"))?;
        let img = mon.capture_image().map_err(|e| format!("Снимок экрана не получился: {e}"))?;
        let (mx, my) = (mon.x().unwrap_or(0), mon.y().unwrap_or(0));
        let dir = data_dir().join("shots");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("capture.png");
        save_png_fast(&img, &path)?;
        let windows = crate::winutil::window_rects()
            .into_iter()
            .map(|(_, r)| [r.left - mx, r.top - my, r.right - r.left, r.bottom - r.top])
            .filter(|r| r[2] > 40 && r[3] > 40)
            .collect();
        Ok(ShotMeta {
            path: path.display().to_string(),
            mode,
            x: mx,
            y: my,
            width: img.width(),
            height: img.height(),
            scale: mon.scale_factor().unwrap_or(1.0) as f64,
            windows,
            stamp: crate::media::now_ms(),
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    *app.state::<AppState>().ext.tools.shot.lock() = Some(meta.clone());
    let win = match app.get_webview_window("shot") {
        Some(w) => w,
        None => WebviewWindowBuilder::new(app, "shot", WebviewUrl::App("index.html".into()))
            .title("ShellPlus — скриншот")
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .disable_drag_drop_handler()
            .build()
            .map_err(|e| e.to_string())?,
    };
    let _ = win.set_position(PhysicalPosition::new(meta.x, meta.y));
    let _ = win.set_size(PhysicalSize::new(meta.width, meta.height));
    let _ = win.emit_to("shot", "shot://open", &meta);
    Ok(())
}

fn save_png_fast(img: &image::RgbaImage, path: &std::path::Path) -> R<()> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::ImageEncoder;
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    PngEncoder::new_with_quality(std::io::BufWriter::new(f), CompressionType::Fast, FilterType::Sub)
        .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn shot_meta(app_h: tauri::AppHandle) -> Option<ShotMeta> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    state.ext.tools.shot.lock().clone()
}

/// Сам снимок байтами (без asset-протокола, чтобы холст не считался «чужим»).
#[tauri::command]
pub async fn shot_image(app_h: tauri::AppHandle) -> R<tauri::ipc::Response> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    let path = state.ext.tools.shot.lock().as_ref().map(|m| m.path.clone()).ok_or("Снимка нет")?;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Картинка из истории буфера байтами.
#[tauri::command]
pub async fn clip_image_bytes(id: String, app_h: tauri::AppHandle) -> R<tauri::ipc::Response> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    let file = state.ext.tools.clip.lock().iter().find(|x| x.id == id).map(|x| x.image.clone()).ok_or("Нет картинки")?;
    let bytes = std::fs::read(clip_dir().join("images").join(file)).map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
pub async fn shot_cancel(app: AppHandle) {
    if let Some(w) = app.get_webview_window("shot") {
        let _ = w.hide();
    }
}

fn copy_image_png(app: &AppHandle, png: &[u8]) -> R<()> {
    let img = image::load_from_memory(png).map_err(|e| e.to_string())?.to_rgba8();
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_image(arboard::ImageData { width: img.width() as usize, height: img.height() as usize, bytes: img.into_raw().into() })
        .map_err(|e| e.to_string())?;
    mark_own_clipboard(app);
    Ok(())
}

fn set_clipboard_text(app: &AppHandle, text: &str) -> R<()> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text.to_string()).map_err(|e| e.to_string())?;
    mark_own_clipboard(app);
    Ok(())
}

fn shots_folder(app: &AppHandle) -> PathBuf {
    let f = app.state::<AppState>().config.read().get_str("screenshots", "folder");
    if f.trim().is_empty() {
        dirs::picture_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default()).join("ShellPlus")
    } else {
        PathBuf::from(f)
    }
}

/// «Готово» в редакторе: копировать, сохранить или загрузить на сервер.
#[tauri::command]
pub async fn shot_finish(app: AppHandle, png_base64: String, action: String) -> R<String> {
    if let Some(w) = app.get_webview_window("shot") {
        let _ = w.hide();
    }
    let png = base64::engine::general_purpose::STANDARD.decode(png_base64.trim_start_matches("data:image/png;base64,")).map_err(|e| e.to_string())?;
    let name = format!("shot-{}.png", chrono_name());
    let result = match action.as_str() {
        "save" => {
            let dir = shots_folder(&app);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let p = dir.join(&name);
            std::fs::write(&p, &png).map_err(|e| e.to_string())?;
            let _ = copy_image_png(&app, &png);
            notify(&app, "screenshot", "Скриншот сохранён", &p.display().to_string());
            p.display().to_string()
        }
        "upload" => {
            let (server, dir, url) = {
                let st = app.state::<AppState>();
                let c = st.config.read();
                (c.get_str("screenshots", "upload_server"), c.get_str("screenshots", "upload_dir"), c.get_str("screenshots", "upload_url"))
            };
            if server.is_empty() || dir.is_empty() {
                return Err("Укажи сервер и папку для загрузки: Настройки → Скриншоты".into());
            }
            let tmp = data_dir().join("shots").join(&name);
            std::fs::write(&tmp, &png).map_err(|e| e.to_string())?;
            crate::ssh::upload(&app, &server, &tmp.display().to_string(), &dir, "shot").await?;
            let _ = std::fs::remove_file(&tmp);
            let link = if url.is_empty() { crate::ssh::join_remote(&dir, &name) } else { format!("{}/{}", url.trim_end_matches('/'), name) };
            set_clipboard_text(&app, &link)?;
            notify(&app, "upload", "Ссылка в буфере", &link);
            link
        }
        _ => {
            copy_image_png(&app, &png)?;
            notify(&app, "screenshot", "Скриншот в буфере", "Вставь его куда нужно: Ctrl+V");
            String::new()
        }
    };
    Ok(result)
}

fn notify(app: &AppHandle, kind: &str, title: &str, body: &str) {
    let _ = app.emit("island://notify", json!({"kind": kind, "title": title, "body": body}));
}

fn chrono_name() -> String {
    // Локальное время без внешних зависимостей: ГГГГММДД-ЧЧММСС по UTC + миллисекунды.
    let ms = crate::media::now_ms();
    let secs = ms / 1000;
    let days = secs / 86400;
    let (y, m, d) = civil_from_days(days);
    let t = secs % 86400;
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}-{:03}", t / 3600, (t / 60) % 60, t % 60, ms % 1000)
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// =============== Буфер обмена ===============

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipItem {
    pub id: String,
    pub kind: String, // text | image | files
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub files: Vec<String>,
    /// Имя PNG-файла в папке images (для картинок)
    #[serde(default)]
    pub image: String,
    /// Маленькое превью картинки (data:URL)
    #[serde(default)]
    pub thumb: String,
    pub ts: i64,
    #[serde(default)]
    pub pinned: bool,
}

fn clip_dir() -> PathBuf {
    data_dir().join("clipboard")
}

fn load_history() -> Vec<ClipItem> {
    std::fs::read_to_string(clip_dir().join("history.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_history(items: &[ClipItem]) {
    let _ = std::fs::create_dir_all(clip_dir());
    if let Ok(t) = serde_json::to_string(items) {
        let _ = crate::config::write_atomic(&clip_dir().join("history.json"), &t);
    }
}

fn mark_own_clipboard(app: &AppHandle) {
    app.state::<AppState>().ext.tools.clip_own_seq.store(clip_seq(), Ordering::SeqCst);
}

#[cfg(windows)]
fn clip_seq() -> u32 {
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}
#[cfg(not(windows))]
fn clip_seq() -> u32 {
    0
}

/// Менеджеры паролей помечают свои записи особыми форматами — такие не сохраняем.
#[cfg(windows)]
fn clip_excluded() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::System::DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW};
    for name in ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore", "CanIncludeInClipboardHistory"] {
        let f = unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) };
        if f != 0 && unsafe { IsClipboardFormatAvailable(f) }.is_ok() {
            return true;
        }
    }
    false
}
#[cfg(not(windows))]
fn clip_excluded() -> bool {
    false
}

pub fn start_clipboard(app: &AppHandle) {
    *app.state::<AppState>().ext.tools.clip.lock() = load_history();
    let app = app.clone();
    std::thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || {
            let mut last = clip_seq();
            loop {
                std::thread::sleep(Duration::from_millis(600));
                let (enabled, max, save_images) = {
                    let st = app.state::<AppState>();
                    let c = st.config.read();
                    (c.get_bool("clipboard", "enabled"), c.get_f64("clipboard", "max_items").clamp(10.0, 1000.0) as usize, c.get_bool("clipboard", "save_images"))
                };
                let seq = clip_seq();
                if seq == last {
                    continue;
                }
                last = seq;
                if !enabled || clip_excluded() || seq == app.state::<AppState>().ext.tools.clip_own_seq.load(Ordering::SeqCst) {
                    continue;
                }
                // Владелец буфера может ещё дописывать форматы.
                std::thread::sleep(Duration::from_millis(80));
                let Ok(mut cb) = arboard::Clipboard::new() else { continue };
                let id = format!("c{:x}", crate::media::now_ms());
                let ts = crate::media::now_ms();
                let item = if let Ok(files) = cb.get().file_list() {
                    if files.is_empty() {
                        None
                    } else {
                        Some(ClipItem { id, kind: "files".into(), text: String::new(), files: files.iter().map(|p| p.display().to_string()).collect(), image: String::new(), thumb: String::new(), ts, pinned: false })
                    }
                } else if let Ok(text) = cb.get_text() {
                    if text.trim().is_empty() {
                        None
                    } else {
                        let text: String = text.chars().take(100_000).collect();
                        Some(ClipItem { id, kind: "text".into(), text, files: vec![], image: String::new(), thumb: String::new(), ts, pinned: false })
                    }
                } else if save_images {
                    cb.get_image().ok().and_then(|img| {
                        let rgba = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned())?;
                        let dir = clip_dir().join("images");
                        std::fs::create_dir_all(&dir).ok()?;
                        let file = format!("{id}.png");
                        save_png_fast(&rgba, &dir.join(&file)).ok()?;
                        let th = image::imageops::thumbnail(&rgba, 240.min(rgba.width()), ((240.0 / rgba.width().max(1) as f32) * rgba.height() as f32).max(1.0).min(240.0) as u32);
                        let thumb = crate::winutil::rgba_to_data_url(th.width(), th.height(), th.as_raw()).unwrap_or_default();
                        Some(ClipItem { id, kind: "image".into(), text: format!("{}×{}", rgba.width(), rgba.height()), files: vec![], image: file, thumb, ts, pinned: false })
                    })
                } else {
                    None
                };
                let Some(item) = item else { continue };
                let st = app.state::<AppState>();
                let snapshot = {
                    let mut list = st.ext.tools.clip.lock();
                    // Повтор того же текста — просто поднимаем наверх.
                    if let Some(pos) = list.iter().position(|x| x.kind == item.kind && x.kind != "image" && x.text == item.text && x.files == item.files) {
                        let mut old = list.remove(pos);
                        old.ts = item.ts;
                        list.insert(0, old);
                    } else {
                        list.insert(0, item);
                    }
                    // Лишнее (кроме закреплённых) удаляем вместе с картинками.
                    let mut kept = 0usize;
                    list.retain(|x| {
                        if x.pinned {
                            return true;
                        }
                        kept += 1;
                        if kept > max {
                            if !x.image.is_empty() {
                                let _ = std::fs::remove_file(clip_dir().join("images").join(&x.image));
                            }
                            return false;
                        }
                        true
                    });
                    list.clone()
                };
                save_history(&snapshot);
                let _ = app.emit("clip://changed", ());
            }
        })
        .ok();
}

#[tauri::command]
pub async fn clip_list(app_h: tauri::AppHandle, query: Option<String>) -> Vec<ClipItem> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    let list = state.ext.tools.clip.lock();
    let q = query.unwrap_or_default().to_lowercase();
    let mut out: Vec<ClipItem> = list
        .iter()
        .filter(|x| q.is_empty() || x.text.to_lowercase().contains(&q) || x.files.iter().any(|f| f.to_lowercase().contains(&q)))
        .cloned()
        .collect();
    out.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.ts.cmp(&a.ts)));
    out
}

#[tauri::command]
pub async fn clip_use(app: AppHandle, id: String, paste: bool) -> R<()> {
    let item = app.state::<AppState>().ext.tools.clip.lock().iter().find(|x| x.id == id).cloned().ok_or("Запись не найдена")?;
    match item.kind.as_str() {
        "text" => set_clipboard_text(&app, &item.text)?,
        "files" => {
            let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
            cb.set().file_list(&item.files).map_err(|e| e.to_string())?;
            mark_own_clipboard(&app);
        }
        "image" => {
            let png = std::fs::read(clip_dir().join("images").join(&item.image)).map_err(|e| e.to_string())?;
            copy_image_png(&app, &png)?;
        }
        _ => {}
    }
    if paste {
        if let Some(w) = app.get_webview_window("clipboard") {
            let _ = w.hide();
        }
        let prev = app.state::<AppState>().prev_foreground.load(Ordering::SeqCst);
        crate::system::imp::set_foreground(prev);
        tokio::time::sleep(Duration::from_millis(120)).await;
        crate::system::imp::release_modifiers();
        crate::system::imp::send_combo(&[0x11, 0x56])?; // Ctrl+V
    }
    Ok(())
}

#[tauri::command]
pub async fn clip_edit(app: AppHandle, id: String, op: String) -> R<()> {
    let st = app.state::<AppState>();
    let snapshot = {
        let mut list = st.ext.tools.clip.lock();
        match op.as_str() {
            "pin" => list.iter_mut().filter(|x| x.id == id).for_each(|x| x.pinned = !x.pinned),
            "delete" => list.retain(|x| {
                if x.id == id && !x.image.is_empty() {
                    let _ = std::fs::remove_file(clip_dir().join("images").join(&x.image));
                }
                x.id != id
            }),
            "clear" => list.retain(|x| {
                if !x.pinned && !x.image.is_empty() {
                    let _ = std::fs::remove_file(clip_dir().join("images").join(&x.image));
                }
                x.pinned
            }),
            _ => return Err("Неизвестная операция".into()),
        }
        list.clone()
    };
    save_history(&snapshot);
    let _ = app.emit("clip://changed", ());
    Ok(())
}

#[tauri::command]
pub async fn clip_image(id: String, app_h: tauri::AppHandle) -> Option<Value> {
    let state = tauri::Manager::state::<AppState>(&app_h);
    let list = state.ext.tools.clip.lock();
    let it = list.iter().find(|x| x.id == id)?;
    Some(json!({"path": clip_dir().join("images").join(&it.image)}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn civil_dates() {
        assert_eq!(super::civil_from_days(0), (1970, 1, 1));
        assert_eq!(super::civil_from_days(20_810), (2026, 12, 23));
    }
}
