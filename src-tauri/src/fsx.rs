//! Свой проводник: файлы на дисках компьютера.
//! Копирование, перенос и удаление идут через системный SHFileOperation, поэтому
//! удаление всегда в Корзину (можно вернуть), а при конфликтах имён Windows показывает свой обычный вопрос.
//! Системный проводник, ассоциации файлов и реестр не трогаются.

use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

type R<T> = Result<T, String>;

#[derive(Serialize)]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime: i64,
    pub ext: String,
    pub hidden: bool,
}

fn entry(p: &Path, m: &std::fs::Metadata) -> FsEntry {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
    #[allow(unused_mut)]
    let mut hidden = name.starts_with('.');
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        hidden |= m.file_attributes() & 0x6 != 0;
    }
    FsEntry {
        ext: if m.is_dir() { String::new() } else { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() },
        is_dir: m.is_dir(),
        size: if m.is_dir() { 0 } else { m.len() },
        mtime: m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0),
        path: p.display().to_string(),
        name,
        hidden,
    }
}

#[tauri::command]
pub async fn fs_list(path: String, hidden: bool) -> R<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = if path.is_empty() { dirs::home_dir().unwrap_or_default() } else { PathBuf::from(&path) };
        let mut out = vec![];
        for e in std::fs::read_dir(&p).map_err(|e| format!("{}: {e}", p.display()))?.flatten() {
            let path = e.path();
            let Ok(m) = std::fs::metadata(&path).or_else(|_| e.metadata()) else { continue };
            let it = entry(&path, &m);
            if !hidden && it.hidden {
                continue;
            }
            out.push(it);
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        let free = disk_free(&p);
        Ok(json!({ "path": p.display().to_string(), "parent": p.parent().map(|x| x.display().to_string()), "entries": out, "free": free }))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Быстрые места и диски.
#[tauri::command]
pub async fn fs_places() -> Value {
    let mut places = vec![];
    let mut add = |id: &str, label: &str, icon: &str, p: Option<PathBuf>| {
        if let Some(p) = p.filter(|p| p.exists()) {
            places.push(json!({ "id": id, "label": label, "icon": icon, "path": p.display().to_string() }));
        }
    };
    add("home", "Домашняя папка", "House", dirs::home_dir());
    add("desktop", "Рабочий стол", "Monitor", dirs::desktop_dir());
    add("downloads", "Загрузки", "Download", dirs::download_dir());
    add("documents", "Документы", "FileText", dirs::document_dir());
    add("pictures", "Изображения", "Image", dirs::picture_dir());
    add("music", "Музыка", "Music", dirs::audio_dir());
    add("videos", "Видео", "Film", dirs::video_dir());
    let drives: Vec<Value> = drive_list()
        .into_iter()
        .map(|d| {
            let (free, total) = disk_free(Path::new(&d)).map(|f| (f[0], f[1])).unwrap_or((0, 0));
            json!({ "path": d, "label": volume_label(&d), "free": free, "total": total })
        })
        .collect();
    json!({ "places": places, "drives": drives })
}

fn drive_list() -> Vec<String> {
    #[cfg(windows)]
    {
        (b'A'..=b'Z').map(|c| format!("{}:\\", c as char)).filter(|d| Path::new(d).exists()).collect()
    }
    #[cfg(not(windows))]
    {
        vec!["/".into()]
    }
}

#[cfg(windows)]
fn volume_label(d: &str) -> String {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetVolumeInformationW;
    let mut name = [0u16; 128];
    unsafe {
        if GetVolumeInformationW(&HSTRING::from(d), Some(&mut name), None, None, None, None).is_ok() {
            let n = name.iter().position(|&c| c == 0).unwrap_or(0);
            let s = String::from_utf16_lossy(&name[..n]);
            if !s.is_empty() {
                return s;
            }
        }
    }
    "Локальный диск".into()
}
#[cfg(not(windows))]
fn volume_label(_d: &str) -> String {
    "Диск".into()
}

/// [свободно, всего] в байтах.
#[cfg(windows)]
fn disk_free(p: &Path) -> Option<[u64; 2]> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut free = 0u64;
    let mut total = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(p.as_os_str()), Some(&mut free), Some(&mut total), None).ok()? };
    Some([free, total])
}
#[cfg(not(windows))]
fn disk_free(_p: &Path) -> Option<[u64; 2]> {
    None
}

/// Превью картинки (PNG), с кэшем на диске по пути, размеру и времени изменения.
#[tauri::command]
pub async fn fs_thumb(path: String, size: u32) -> R<tauri::ipc::Response> {
    let bytes = tauri::async_runtime::spawn_blocking(move || -> R<Vec<u8>> {
        let p = PathBuf::from(&path);
        let m = std::fs::metadata(&p).map_err(|e| e.to_string())?;
        if m.len() > 200 * 1024 * 1024 {
            return Err("слишком большой файл".into());
        }
        let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let size = size.clamp(32, 512);
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (path.to_lowercase(), mtime, size).hash(&mut h);
        let cache = crate::config::data_dir().join("thumbs").join(format!("{:016x}.png", h.finish()));
        if let Ok(b) = std::fs::read(&cache) {
            return Ok(b);
        }
        let img = image::open(&p).map_err(|e| e.to_string())?.thumbnail(size, size);
        let mut buf = std::io::Cursor::new(vec![]);
        img.write_to(&mut buf, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        let b = buf.into_inner();
        if let Some(d) = cache.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&cache, &b);
        Ok(b)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Иконка файла как data:URL. Для обычных файлов — по расширению (одна на тип), для exe/ico/lnk — своя.
#[tauri::command]
pub async fn fs_icon(path: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::winutil::icon_data_url(&path)
    })
    .await
    .ok()
    .flatten()
}

fn unique_name(dir: &Path, base: &str) -> PathBuf {
    let mut p = dir.join(base);
    let mut i = 2;
    while p.exists() {
        p = dir.join(format!("{base} ({i})"));
        i += 1;
    }
    p
}

#[tauri::command]
pub async fn fs_mkdir(dir: String, name: Option<String>) -> R<String> {
    let p = unique_name(Path::new(&dir), name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or("Новая папка"));
    std::fs::create_dir(&p).map_err(|e| e.to_string())?;
    Ok(p.display().to_string())
}

#[tauri::command]
pub async fn fs_rename(path: String, name: String) -> R<String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("В имени нельзя использовать \\ / : * ? \" < > |".into());
    }
    let p = PathBuf::from(&path);
    let to = p.parent().ok_or("нет папки")?.join(name);
    if to.exists() && to != p {
        return Err("Файл с таким именем уже есть".into());
    }
    std::fs::rename(&p, &to).map_err(|e| e.to_string())?;
    Ok(to.display().to_string())
}

/// copy | move | trash. Удаление — только в Корзину.
#[tauri::command]
pub async fn fs_op(op: String, paths: Vec<String>, dest: Option<String>) -> R<()> {
    if paths.is_empty() {
        return Ok(());
    }
    tracing::info!("проводник: {op} {} шт. → {}", paths.len(), dest.clone().unwrap_or_default());
    tauri::async_runtime::spawn_blocking(move || imp::file_op(&op, &paths, dest.as_deref())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fs_open(path: String) -> R<()> {
    crate::system::imp::shell_execute(&path, "", "open", "", true)
}

/// Показать файл в обычном проводнике Windows.
#[tauri::command]
pub async fn fs_reveal(path: String) -> R<()> {
    #[cfg(windows)]
    {
        let p = Path::new(&path);
        let r = if p.is_dir() {
            std::process::Command::new("explorer.exe").arg(&path).spawn()
        } else {
            std::process::Command::new("explorer.exe").arg(format!("/select,{path}")).spawn()
        };
        r.map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("только в Windows".into())
    }
}

/// Поиск по имени внутри папки (с подпапками), не больше 500 совпадений и 6 уровней.
#[tauri::command]
pub async fn fs_search(dir: String, query: String, hidden: bool) -> R<Vec<FsEntry>> {
    let q = query.to_lowercase();
    if q.trim().is_empty() {
        return Ok(vec![]);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = vec![];
        let mut stack = vec![(PathBuf::from(&dir), 0u32)];
        let started = std::time::Instant::now();
        while let Some((d, depth)) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let Ok(m) = e.metadata() else { continue };
                let it = entry(&p, &m);
                if !hidden && it.hidden {
                    continue;
                }
                if m.is_dir() && depth < 6 && !m.file_type().is_symlink() {
                    stack.push((p.clone(), depth + 1));
                }
                if it.name.to_lowercase().contains(&q) {
                    out.push(it);
                    if out.len() >= 500 {
                        return Ok(out);
                    }
                }
            }
            if started.elapsed().as_secs() > 8 {
                break;
            }
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(windows)]
mod imp {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FO_COPY, FO_DELETE, FO_MOVE, SHFILEOPSTRUCTW};

    fn multi(paths: &[String]) -> Vec<u16> {
        let mut v = vec![];
        for p in paths {
            v.extend(p.encode_utf16());
            v.push(0);
        }
        v.push(0);
        v
    }

    pub fn file_op(op: &str, paths: &[String], dest: Option<&str>) -> Result<(), String> {
        let from = multi(paths);
        let to = dest.map(|d| multi(&[d.to_string()]));
        let (func, flags) = match op {
            "copy" => (FO_COPY, FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR),
            "move" => (FO_MOVE, FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR),
            // В Корзину без лишнего вопроса: удаление из ShellPlus всегда можно отменить.
            "trash" => (FO_DELETE, FOF_ALLOWUNDO | FOF_NOCONFIRMATION),
            _ => return Err("неизвестная операция".into()),
        };
        if func != FO_DELETE && to.is_none() {
            return Err("не указана папка назначения".into());
        }
        let mut s = SHFILEOPSTRUCTW {
            wFunc: func,
            pFrom: PCWSTR(from.as_ptr()),
            pTo: to.as_ref().map(|t| PCWSTR(t.as_ptr())).unwrap_or(PCWSTR::null()),
            fFlags: flags.0 as u16,
            ..Default::default()
        };
        let r = unsafe { SHFileOperationW(&mut s) };
        if s.fAnyOperationsAborted.as_bool() {
            return Err("операция отменена".into());
        }
        if r != 0 {
            return Err(format!("Windows не смогла выполнить операцию (код {r})"));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;
    pub fn file_op(op: &str, paths: &[String], dest: Option<&str>) -> Result<(), String> {
        let dest = Path::new(dest.unwrap_or(""));
        for p in paths {
            let src = Path::new(p);
            let to = dest.join(src.file_name().ok_or("нет имени")?);
            match op {
                "move" => std::fs::rename(src, &to).map_err(|e| e.to_string())?,
                "copy" if src.is_file() => {
                    std::fs::copy(src, &to).map_err(|e| e.to_string())?;
                }
                _ => return Err("на этой системе операция не поддерживается".into()),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_mkdir_rename_search() {
        let tmp = std::env::temp_dir().join(format!("fsx-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Отчёт.txt"), "x").unwrap();
        let d = tmp.display().to_string();
        tauri::async_runtime::block_on(async {
            let a = fs_mkdir(d.clone(), None).await.unwrap();
            let b = fs_mkdir(d.clone(), None).await.unwrap();
            assert!(b.ends_with("Новая папка (2)"), "{b}");
            let r = fs_rename(a, "Фото".into()).await.unwrap();
            assert!(r.ends_with("Фото"));
            assert!(fs_rename(r.clone(), "a/b".into()).await.is_err());
            let l = fs_list(d.clone(), false).await.unwrap();
            let names: Vec<&str> = l["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
            assert_eq!(names, vec!["Новая папка (2)", "Фото", "Отчёт.txt"]);
            let found = fs_search(d.clone(), "отч".into(), false).await.unwrap();
            assert_eq!(found.len(), 1);
            fs_op("move".into(), vec![tmp.join("Отчёт.txt").display().to_string()], Some(r.clone())).await.unwrap();
            assert!(Path::new(&r).join("Отчёт.txt").exists());
        });
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
