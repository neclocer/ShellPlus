use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

type R<T> = Result<T, String>;

pub const SIZE: f64 = 520.0;
const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif"];

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).map(|e| IMAGE_EXT.contains(&e.to_lowercase().as_str())).unwrap_or(false)
}

pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for i in 2..10_000 {
        let p = dir.join(format!("{stem} ({i}).{ext}"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem} ({}).{ext}", crate::media::now_ms()))
}

fn parts(p: &Path) -> (PathBuf, String) {
    (p.parent().map(Path::to_path_buf).unwrap_or_default(), p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".into()))
}

pub fn save_as(img: &image::DynamicImage, out: &Path, fmt: &str, quality: u8) -> R<()> {
    let f = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut w = std::io::BufWriter::new(f);
    match fmt {
        "jpg" => {
            let rgb = img.to_rgb8();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, quality).encode_image(&rgb).map_err(|e| e.to_string())
        }
        "webp" => {
            let rgba = img.to_rgba8();
            image::codecs::webp::WebPEncoder::new_lossless(&mut w)
                .encode(rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())
        }
        _ => img.write_to(&mut w, image::ImageFormat::Png).map_err(|e| e.to_string()),
    }
}

pub fn convert(p: &Path, fmt: &str) -> R<PathBuf> {
    let img = image::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let (dir, stem) = parts(p);
    let out = unique_path(&dir, &stem, fmt);
    save_as(&img, &out, fmt, 90)?;
    Ok(out)
}

pub fn compress(p: &Path) -> R<PathBuf> {
    let img = image::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let max = 2560;
    let img = if img.width() > max || img.height() > max { img.resize(max, max, image::imageops::FilterType::Lanczos3) } else { img };
    let (dir, stem) = parts(p);
    let out = unique_path(&dir, &format!("{stem} (сжато)"), "jpg");
    save_as(&img, &out, "jpg", 78)?;
    Ok(out)
}

pub fn square(p: &Path) -> R<PathBuf> {
    let img = image::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let s = img.width().min(img.height());
    let c = img.crop_imm((img.width() - s) / 2, (img.height() - s) / 2, s, s);
    let (dir, stem) = parts(p);
    let ext = p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).unwrap_or_else(|| "png".into());
    let fmt = match ext.as_str() {
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        _ => "png",
    };
    let out = unique_path(&dir, &format!("{stem} (квадрат)"), if fmt == "jpg" { "jpg" } else { fmt });
    save_as(&c, &out, fmt, 92)?;
    Ok(out)
}

pub fn remove_background(img: &image::RgbaImage, tolerance: f32) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    let mut out = img.clone();
    if w < 3 || h < 3 {
        return out;
    }
    let mut border: Vec<[u8; 3]> = vec![];
    for x in 0..w {
        border.push(rgb(img.get_pixel(x, 0)));
        border.push(rgb(img.get_pixel(x, h - 1)));
    }
    for y in 0..h {
        border.push(rgb(img.get_pixel(0, y)));
        border.push(rgb(img.get_pixel(w - 1, y)));
    }
    let median = |i: usize| {
        let mut v: Vec<u8> = border.iter().map(|c| c[i]).collect();
        v.sort_unstable();
        v[v.len() / 2]
    };
    let bg = [median(0), median(1), median(2)];
    let dist = |c: [u8; 3]| ((c[0] as f32 - bg[0] as f32).powi(2) + (c[1] as f32 - bg[1] as f32).powi(2) + (c[2] as f32 - bg[2] as f32).powi(2)).sqrt();
    let mut seen = vec![false; (w * h) as usize];
    let mut stack: Vec<(u32, u32)> = vec![];
    for x in 0..w {
        stack.push((x, 0));
        stack.push((x, h - 1));
    }
    for y in 0..h {
        stack.push((0, y));
        stack.push((w - 1, y));
    }
    while let Some((x, y)) = stack.pop() {
        let i = (y * w + x) as usize;
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let d = dist(rgb(img.get_pixel(x, y)));
        if d > tolerance * 1.6 {
            continue;
        }
        let px = out.get_pixel_mut(x, y);
        let a = if d <= tolerance { 0.0 } else { (d - tolerance) / (tolerance * 0.6) };
        px[3] = (px[3] as f32 * a.clamp(0.0, 1.0)) as u8;
        if d > tolerance {
            continue;
        }
        if x > 0 {
            stack.push((x - 1, y));
        }
        if x + 1 < w {
            stack.push((x + 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if y + 1 < h {
            stack.push((x, y + 1));
        }
    }
    out
}

fn rgb(p: &image::Rgba<u8>) -> [u8; 3] {
    [p[0], p[1], p[2]]
}

pub fn no_background(p: &Path) -> R<PathBuf> {
    let img = image::open(p).map_err(|e| format!("{}: {e}", p.display()))?.to_rgba8();
    let out_img = remove_background(&img, 38.0);
    let (dir, stem) = parts(p);
    let out = unique_path(&dir, &format!("{stem} (без фона)"), "png");
    out_img.save(&out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn add_to_zip(z: &mut zip::ZipWriter<std::fs::File>, base: &Path, p: &Path, depth: usize) -> R<()> {
    if depth > 32 {
        return Ok(());
    }
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let rel = p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/");
    if p.is_dir() {
        z.add_directory(format!("{rel}/"), opts).map_err(|e| e.to_string())?;
        for e in std::fs::read_dir(p).map_err(|e| e.to_string())?.flatten() {
            add_to_zip(z, base, &e.path(), depth + 1)?;
        }
    } else {
        z.start_file(rel, opts).map_err(|e| e.to_string())?;
        let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, z).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn make_zip(paths: &[PathBuf]) -> R<PathBuf> {
    let first = paths.first().ok_or("Нет файлов")?;
    let dir = first.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = if paths.len() == 1 { first.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Архив".into()) } else { "Архив".to_string() };
    let out = unique_path(&dir, &stem, "zip");
    let f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    for p in paths {
        add_to_zip(&mut z, &dir, p, 0)?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn run_action(action: &str, paths: &[PathBuf]) -> R<(usize, Vec<PathBuf>)> {
    let mut out = vec![];
    let mut done = 0;
    let mut errors = vec![];
    match action {
        "zip" => {
            out.push(make_zip(paths)?);
            done = paths.len();
        }
        "jpg" | "png" | "webp" | "compress" | "square" | "nobg" => {
            for p in paths.iter().filter(|p| is_image(p)) {
                let r = match action {
                    "compress" => compress(p),
                    "square" => square(p),
                    "nobg" => no_background(p),
                    fmt => convert(p, fmt),
                };
                match r {
                    Ok(o) => {
                        out.push(o);
                        done += 1;
                    }
                    Err(e) => errors.push(e),
                }
            }
            if done == 0 {
                return Err(errors.into_iter().next().unwrap_or_else(|| "Здесь нет картинок: PNG, JPG, WebP, BMP или GIF".into()));
            }
        }
        _ => return Err("Неизвестное действие".into()),
    }
    Ok((done, out))
}

fn label(action: &str) -> &'static str {
    match action {
        "jpg" => "в JPG",
        "png" => "в PNG",
        "webp" => "в WebP",
        "compress" => "сжато",
        "square" => "обрезано в квадрат",
        "nobg" => "фон убран",
        "zip" => "в ZIP",
        "copy" => "в буфере",
        "path" => "путь скопирован",
        _ => "готово",
    }
}

#[tauri::command]
pub async fn file_action(app: AppHandle, action: String, paths: Vec<String>) -> R<String> {
    hide(&app);
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).filter(|p| p.exists()).collect();
    if paths.is_empty() {
        return Err("Файлы не найдены".into());
    }
    match action.as_str() {
        "copy" => {
            let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
            cb.set().file_list(&paths).map_err(|e| e.to_string())?;
        }
        "path" => {
            let text = paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\r\n");
            arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).map_err(|e| e.to_string())?;
        }
        "lockers" => {
            crate::windows_mgr::open_tool(&app, "ghost", &paths[0].display().to_string()).map_err(|e| e.to_string())?;
            return Ok(String::new());
        }
        _ => {
            let a = action.clone();
            let ps = paths.clone();
            let (n, outs) = tauri::async_runtime::spawn_blocking(move || run_action(&a, &ps)).await.map_err(|e| e.to_string())?.inspect_err(|e| {
                let _ = app.emit("island://notify", json!({"kind": "error", "title": "Файлы", "body": e}));
            })?;
            let name = outs.first().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let _ = app.emit("island://notify", json!({"kind": "file", "icon": "Check", "title": format!("{n} {}: {}", if n == 1 { "файл" } else { "файлов" }, label(&action)), "body": name}));
            return Ok(name);
        }
    }
    let _ = app.emit("island://notify", json!({"kind": "file", "icon": "Check", "title": format!("{} {}", paths.len(), label(&action)), "body": paths[0].file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()}));
    Ok(String::new())
}

#[tauri::command]
pub async fn filewheel_hide(app: AppHandle) {
    hide(&app);
}

pub fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("filewheel") {
        let _ = w.hide();
        let _ = w.emit_to("filewheel", "filewheel://close", ());
    }
}

fn show_at(app: &AppHandle, x: f64, y: f64) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        let app = app2;
        let win = match app.get_webview_window("filewheel") {
            Some(w) => w,
            None => match tauri::WebviewWindowBuilder::new(&app, "filewheel", tauri::WebviewUrl::App("index.html".into()))
                .title("ShellPlus")
                .transparent(true)
                .decorations(false)
                .shadow(false)
                .resizable(false)
                .skip_taskbar(true)
                .always_on_top(true)
                .focused(false)
                .visible(false)
                .inner_size(SIZE, SIZE)
                .build()
            {
                Ok(w) => w,
                Err(e) => {
                    tracing::warn!("колесо файлов: {e}");
                    return;
                }
            },
        };
        let s = app.monitor_from_point(x, y).ok().flatten().map(|m| m.scale_factor()).unwrap_or(1.0);
        let size = SIZE * s;
        let _ = win.set_position(PhysicalPosition::new((x - size / 2.0) as i32, (y - size / 2.0) as i32));
        let _ = win.emit_to("filewheel", "filewheel://open", ());
        let _ = win.show();
    });
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{COLORREF, HWND, POINT};
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub fn cursor() -> Option<(f64, f64)> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p).ok().map(|_| (p.x as f64, p.y as f64)) }
    }

    pub fn root_at(x: i32, y: i32) -> (isize, String) {
        unsafe {
            let h = WindowFromPoint(POINT { x, y });
            if h.0.is_null() {
                return (0, String::new());
            }
            let r = GetAncestor(h, GA_ROOT);
            let mut buf = [0u16; 64];
            let n = GetClassNameW(r, &mut buf);
            (r.0 as isize, String::from_utf16_lossy(&buf[..n.max(0) as usize]))
        }
    }

    pub fn ghost(h: isize) -> Option<isize> {
        unsafe {
            let hw = HWND(h as *mut _);
            let old = GetWindowLongPtrW(hw, GWL_EXSTYLE);
            if old & WS_EX_LAYERED.0 as isize != 0 {
                return None;
            }
            SetWindowLongPtrW(hw, GWL_EXSTYLE, old | WS_EX_LAYERED.0 as isize | WS_EX_TRANSPARENT.0 as isize);
            let _ = SetLayeredWindowAttributes(hw, COLORREF(0), 0, LWA_ALPHA);
            Some(old)
        }
    }

    pub fn unghost(h: isize, old: isize) {
        unsafe {
            let hw = HWND(h as *mut _);
            SetWindowLongPtrW(hw, GWL_EXSTYLE, old);
            let _ = windows::Win32::Graphics::Gdi::RedrawWindow(Some(hw), None, None, windows::Win32::Graphics::Gdi::RDW_INVALIDATE | windows::Win32::Graphics::Gdi::RDW_ALLCHILDREN | windows::Win32::Graphics::Gdi::RDW_FRAME);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn cursor() -> Option<(f64, f64)> {
        None
    }
    pub fn root_at(_x: i32, _y: i32) -> (isize, String) {
        (0, String::new())
    }
    pub fn ghost(_h: isize) -> Option<isize> {
        None
    }
    pub fn unghost(_h: isize, _old: isize) {}
}

pub fn cursor() -> Option<(f64, f64)> {
    imp::cursor()
}

pub fn is_file_source(class: &str) -> bool {
    matches!(class, "CabinetWClass" | "ExploreWClass" | "Progman" | "WorkerW")
}

fn modifier_vk(name: &str) -> i32 {
    match name {
        "ctrl" => 0x11,
        "shift" => 0x10,
        _ => 0x12,
    }
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("file-drag".into())
        .spawn(move || {
            let sys = crate::system::imp::key_down;
            let mut down: Option<(f64, f64, isize, String, Instant)> = None;
            let mut dragging = false;
            let mut wheel_shown = false;
            let mut ghosted: Option<(isize, isize)> = None;
            let mut prev_mod = false;
            let mut prev_shift = false;
            loop {
                let (wheel_on, key, through_on) = {
                    let st = app.state::<crate::AppState>();
                    let c = st.config.read();
                    (c.get("general", "file_wheel").as_bool().unwrap_or(true), c.get_str("general", "file_wheel_key"), c.get("general", "drag_through").as_bool().unwrap_or(false))
                };
                if !wheel_on && !through_on {
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
                std::thread::sleep(Duration::from_millis(if down.is_some() { 25 } else { 60 }));
                let left = crate::system::imp::mouse_left_down();
                let Some((px, py)) = imp::cursor() else { continue };
                let p = PhysicalPosition::new(px, py);
                match (&down, left) {
                    (None, true) => {
                        let (h, class) = imp::root_at(p.x as i32, p.y as i32);
                        down = Some((p.x, p.y, h, class, Instant::now()));
                        dragging = false;
                        prev_mod = sys(modifier_vk(&key));
                        prev_shift = sys(0x10);
                    }
                    (Some((x0, y0, h, class, _)), true) => {
                        if !dragging && is_file_source(class) && ((p.x - x0).powi(2) + (p.y - y0).powi(2)).sqrt() > 12.0 {
                            dragging = true;
                        }
                        let m = sys(modifier_vk(&key));
                        let sh = sys(0x10);
                        if dragging {
                            if wheel_on && m && !prev_mod && !wheel_shown {
                                wheel_shown = true;
                                show_at(&app, p.x, p.y);
                            }
                            if through_on && key != "shift" && sh && !prev_shift && ghosted.is_none() && (class == "CabinetWClass" || class == "ExploreWClass") {
                                ghosted = imp::ghost(*h).map(|old| (*h, old));
                            }
                        }
                        prev_mod = m;
                        prev_shift = sh;
                    }
                    (Some(_), false) => {
                        if let Some((h, old)) = ghosted.take() {
                            std::thread::sleep(Duration::from_millis(120));
                            imp::unghost(h, old);
                        }
                        if wheel_shown {
                            let app2 = app.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(700));
                                let _ = app2.emit_to("filewheel", "filewheel://released", ());
                            });
                        }
                        down = None;
                        dragging = false;
                        wheel_shown = false;
                    }
                    (None, false) => {}
                }
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shellplus-fw-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample(dir: &Path) -> PathBuf {
        let mut img = image::RgbaImage::from_pixel(60, 40, image::Rgba([250, 250, 250, 255]));
        for y in 10..30 {
            for x in 20..40 {
                img.put_pixel(x, y, image::Rgba([200, 20, 20, 255]));
            }
        }
        let p = dir.join("photo.png");
        img.save(&p).unwrap();
        p
    }

    #[test]
    fn converts_and_names_without_overwrite() {
        let d = tmp("conv");
        let p = sample(&d);
        let a = convert(&p, "jpg").unwrap();
        assert_eq!(a.file_name().unwrap(), "photo.jpg");
        let b = convert(&p, "jpg").unwrap();
        assert_eq!(b.file_name().unwrap(), "photo (2).jpg");
        let w = convert(&p, "webp").unwrap();
        assert!(image::open(&w).is_ok());
        let s = square(&p).unwrap();
        let si = image::open(&s).unwrap();
        assert_eq!((si.width(), si.height()), (40, 40));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn background_removed_keeps_subject() {
        let d = tmp("bg");
        let p = sample(&d);
        let out = no_background(&p).unwrap();
        let img = image::open(&out).unwrap().to_rgba8();
        assert_eq!(img.get_pixel(0, 0)[3], 0);
        assert_eq!(img.get_pixel(30, 20)[3], 255);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn zips_files_and_folders() {
        let d = tmp("zip");
        let p = sample(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub").join("a.txt"), "hello").unwrap();
        let z = make_zip(&[p, d.join("sub")]).unwrap();
        let mut ar = zip::ZipArchive::new(std::fs::File::open(&z).unwrap()).unwrap();
        let names: Vec<String> = (0..ar.len()).map(|i| ar.by_index(i).unwrap().name().to_string()).collect();
        assert!(names.contains(&"photo.png".to_string()));
        assert!(names.contains(&"sub/a.txt".to_string()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rejects_non_images() {
        let d = tmp("ni");
        let t = d.join("a.txt");
        std::fs::write(&t, "x").unwrap();
        assert!(run_action("jpg", &[t]).is_err());
        assert!(is_file_source("CabinetWClass"));
        assert!(!is_file_source("Chrome_WidgetWin_1"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
