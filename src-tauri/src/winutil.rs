//! Окна рабочего стола для дока: список открытых окон, иконки программ, активация,
//! автоскрытие панели задач.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct WinInfo {
    pub hwnd: isize,
    pub title: String,
    pub exe: String,
    /// AppUserModelID окна (есть у UWP/MSIX и многих обычных программ) — по нему берётся иконка из «Приложений».
    pub aumid: Option<String>,
    pub minimized: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// RGBA → PNG → data:URL.
pub fn rgba_to_data_url(w: u32, h: u32, rgba: &[u8]) -> Option<String> {
    use base64::Engine;
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().ok()?;
        wr.write_image_data(rgba).ok()?;
    }
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{BOOL, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Shell::{SHAppBarMessage, SHGetFileInfoW, ABM_GETSTATE, ABM_SETSTATE, APPBARDATA, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::*;

    unsafe extern "system" fn enum_proc(h: HWND, lp: LPARAM) -> BOOL {
        let list = unsafe { &mut *(lp.0 as *mut Vec<HWND>) };
        list.push(h);
        BOOL(1)
    }

    fn is_app_window(h: HWND) -> bool {
        unsafe {
            if !IsWindowVisible(h).as_bool() {
                return false;
            }
            if GetWindow(h, GW_OWNER).map(|o| !o.0.is_null()).unwrap_or(false) {
                return false;
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0 {
                return false;
            }
            let mut cloaked: u32 = 0;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            if cloaked != 0 {
                return false;
            }
            GetWindowTextLengthW(h) > 0
        }
    }

    pub fn list_windows() -> Vec<WinInfo> {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let mut hs: Vec<HWND> = vec![];
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut hs as *mut _ as isize));
        }
        let fg = unsafe { GetForegroundWindow() };
        let own = std::process::id();
        let mut out = vec![];
        for h in hs {
            if !is_app_window(h) {
                continue;
            }
            let pid = crate::system::imp::window_pid(h.0 as isize);
            if pid == own {
                continue;
            }
            let mut buf = [0u16; 512];
            let n = unsafe { GetWindowTextW(h, &mut buf) };
            let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            let exe = crate::system::imp::process_exe(pid).unwrap_or_default();
            if exe.to_lowercase().ends_with("\\explorer.exe") && title == "Program Manager" {
                continue;
            }
            out.push(WinInfo {
                hwnd: h.0 as isize,
                title,
                aumid: window_aumid(h.0 as isize).or_else(|| crate::system::imp::process_aumid(pid)),
                exe,
                minimized: unsafe { IsIconic(h).as_bool() },
                active: h == fg,
            });
        }
        out
    }

    /// Нажатие на окно в доке: активное — свернуть, иначе — развернуть и показать.
    pub fn activate(hwnd: isize) {
        let h = HWND(hwnd as *mut _);
        unsafe {
            if GetForegroundWindow() == h && !IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_MINIMIZE);
            } else {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                let _ = SetForegroundWindow(h);
            }
        }
    }

    pub fn close_window(hwnd: isize) {
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, Default::default(), Default::default());
        }
    }

    fn hicon_to_rgba(icon: HICON) -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            let mut ii = ICONINFO::default();
            GetIconInfo(icon, &mut ii).ok()?;
            let color = ii.hbmColor;
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, ..Default::default() },
                ..Default::default()
            };
            let dc = GetDC(None);
            // Узнаём размер
            GetDIBits(dc, color, 0, 0, None, &mut bmi, DIB_RGB_COLORS);
            let (w, h) = (bmi.bmiHeader.biWidth.unsigned_abs(), bmi.bmiHeader.biHeight.unsigned_abs());
            let mut res = None;
            if w > 0 && h > 0 && w <= 512 && h <= 512 {
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB.0;
                bmi.bmiHeader.biHeight = -(h as i32); // сверху вниз
                let mut buf = vec![0u8; (w * h * 4) as usize];
                if GetDIBits(dc, color, 0, h, Some(buf.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS) > 0 {
                    // BGRA → RGBA; у старых иконок без альфы делаем фон непрозрачным
                    let has_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
                    for p in buf.chunks_exact_mut(4) {
                        p.swap(0, 2);
                        if !has_alpha {
                            p[3] = 255;
                        }
                    }
                    res = Some((w, h, buf));
                }
            }
            ReleaseDC(None, dc);
            let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
            let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
            res
        }
    }


    fn hbitmap_to_rgba(bmp: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, ..Default::default() },
                ..Default::default()
            };
            let dc = GetDC(None);
            GetDIBits(dc, bmp, 0, 0, None, &mut bmi, DIB_RGB_COLORS);
            let (w, h) = (bmi.bmiHeader.biWidth.unsigned_abs(), bmi.bmiHeader.biHeight.unsigned_abs());
            let mut res = None;
            if w > 0 && h > 0 && w <= 512 && h <= 512 {
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB.0;
                bmi.bmiHeader.biHeight = -(h as i32);
                let mut buf = vec![0u8; (w * h * 4) as usize];
                if GetDIBits(dc, bmp, 0, h, Some(buf.as_mut_ptr() as *mut _), &mut bmi, DIB_RGB_COLORS) > 0 {
                    let has_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
                    for p in buf.chunks_exact_mut(4) {
                        p.swap(0, 2);
                        let a = p[3];
                        if !has_alpha {
                            p[3] = 255;
                        } else if a > 0 && a < 255 {
                            // Картинка от оболочки с предумноженной альфой — возвращаем обычную.
                            for c in 0..3 {
                                p[c] = ((p[c] as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
                            }
                        }
                    }
                    res = Some((w, h, buf));
                }
            }
            ReleaseDC(None, dc);
            res
        }
    }

    /// Иконка через оболочку Windows (как в Пуске): по пути к файлу или по AppUserModelID.
    /// Работает и для программ из Microsoft Store (MSIX/UWP), у которых exe лежит в закрытой папке.
    pub fn shell_image(target: &str, by_aumid: bool, size: i32) -> Option<(u32, u32, Vec<u8>)> {
        use windows::core::Interface;
        use windows::Win32::Foundation::SIZE;
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        use windows::Win32::UI::Shell::{
            FOLDERID_AppsFolder, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SHCreateItemInKnownFolder, KF_FLAG_DEFAULT, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
        };
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let item: IShellItem = if by_aumid {
                SHCreateItemInKnownFolder(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, &HSTRING::from(target)).ok()?
            } else {
                SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?
            };
            let f: IShellItemImageFactory = item.cast().ok()?;
            let bmp = f.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
            let r = hbitmap_to_rgba(bmp);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            r
        }
    }

    pub fn window_aumid(h: isize) -> Option<String> {
        use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
        use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
        use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
        unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(HWND(h as *mut _)).ok()?;
            let v = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
            let p = PropVariantToStringAlloc(&v).ok()?;
            let s = p.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
            s.filter(|s| !s.is_empty())
        }
    }

    /// Иконка, которую окно показывает само (WM_GETICON или иконка класса окна).
    pub fn window_icon_rgba(h: isize) -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            let hwnd = HWND(h as *mut _);
            let mut res = 0usize;
            let _ = SendMessageTimeoutW(hwnd, WM_GETICON, WPARAM(ICON_BIG as usize), LPARAM(0), SMTO_ABORTIFHUNG, 150, Some(&mut res));
            if res == 0 {
                res = GetClassLongPtrW(hwnd, GCLP_HICON);
            }
            if res == 0 {
                let _ = SendMessageTimeoutW(hwnd, WM_GETICON, WPARAM(ICON_SMALL2 as usize), LPARAM(0), SMTO_ABORTIFHUNG, 150, Some(&mut res));
            }
            if res == 0 {
                return None;
            }
            // Иконку окна не уничтожаем: она принадлежит окну.
            hicon_to_rgba(HICON(res as *mut _))
        }
    }

    /// Программа из Microsoft Store (exe в WindowsApps): её AppUserModelID и файл логотипа из AppxManifest.xml.
    pub fn package_info(exe: &str) -> Option<(String, Option<std::path::PathBuf>)> {
        let lower = exe.to_lowercase();
        let i = lower.find("\\windowsapps\\")?;
        let rest = &exe[i + "\\windowsapps\\".len()..];
        let folder = rest.split('\\').next()?;
        let root = std::path::Path::new(&exe[..i + "\\windowsapps\\".len()]).join(folder);
        // Папка пакета: Имя_Версия_Платформа__ИдИздателя → семейство Имя_ИдИздателя.
        let name = folder.split('_').next()?;
        let publisher_id = folder.rsplit("__").next().filter(|p| *p != folder)?;
        let manifest = std::fs::read_to_string(root.join("AppxManifest.xml")).ok()?;
        let app_id = manifest.split("<Application ").nth(1).and_then(|t| attr(t, "Id")).unwrap_or_else(|| "App".into());
        let logo = manifest
            .split("Square44x44Logo=\"")
            .nth(1)
            .and_then(|t| t.split('"').next())
            .or_else(|| manifest.split("<Logo>").nth(1).and_then(|t| t.split("</Logo>").next()))
            .and_then(|rel| find_logo(&root, rel));
        Some((format!("{name}_{publisher_id}!{app_id}"), logo))
    }

    fn attr(tag: &str, name: &str) -> Option<String> {
        let key = format!("{name}=\"");
        let t = &tag[tag.find(&key)? + key.len()..];
        Some(t[..t.find('"')?].to_string())
    }

    /// Логотип в пакете лежит с суффиксами масштаба: icon.targetsize-48.png, icon.scale-200.png…
    fn find_logo(root: &std::path::Path, rel: &str) -> Option<std::path::PathBuf> {
        let p = root.join(rel.replace('/', "\\"));
        if p.exists() {
            return Some(p);
        }
        let dir = p.parent()?;
        let stem = p.file_stem()?.to_string_lossy().to_lowercase();
        let mut best: Option<(i32, std::path::PathBuf)> = None;
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.starts_with(&(stem.clone() + ".")) || !n.ends_with(".png") {
                continue;
            }
            // Чем ближе к 64 px и без «unplated»-подложки, тем лучше.
            let score = if n.contains("targetsize-64") { 0 } else if n.contains("targetsize-48") { 1 } else if n.contains("scale-200") { 2 } else if n.contains("targetsize-256") { 3 } else { 5 }
                + if n.contains("contrast") { 10 } else { 0 };
            if best.as_ref().is_none_or(|b| score < b.0) {
                best = Some((score, e.path()));
            }
        }
        best.map(|b| b.1)
    }

    /// AUMID программы из меню «Пуск» (shell:AppsFolder), чьё семейство пакета совпадает.
    /// Нужен, когда у пакета Application Id не «App» или манифест не прочитался.
    pub fn apps_folder_find(family: &str) -> Option<String> {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN_PARENTRELATIVEPARSING};
        let prefix = format!("{}!", family.to_lowercase());
        unsafe {
            let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None).ok()?;
            let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems).ok()?;
            for _ in 0..3000 {
                let mut one = [None];
                let mut got = 0u32;
                if items.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                    break;
                }
                let Some(it) = one[0].take() else { break };
                if let Ok(p) = it.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) {
                    let name = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const _));
                    if name.to_lowercase().starts_with(&prefix) {
                        return Some(name);
                    }
                }
            }
            None
        }
    }

    /// Иконка программы для дока: AUMID окна → пакет Store → иконка из exe → оболочка Windows → иконка самого окна.
    /// В `steps` пишется, что пробовали и что вышло, — это уходит в лог, если ничего не нашлось.
    pub fn app_icon_rgba_steps(path: &str, hwnd: Option<isize>, aumid: Option<&str>, size: i32, steps: &mut Vec<String>) -> Option<(u32, u32, Vec<u8>)> {
        let mut aumid = aumid.map(|s| s.to_string());
        if aumid.is_none() {
            if let Some(h) = hwnd {
                aumid = window_aumid(h);
                steps.push(format!("AUMID окна: {aumid:?}"));
                if aumid.is_none() {
                    let pid = crate::system::imp::window_pid(h);
                    aumid = crate::system::imp::process_aumid(pid);
                    steps.push(format!("AUMID процесса {pid}: {aumid:?}"));
                }
            } else {
                steps.push("окна нет".into());
            }
        }
        if let Some(a) = aumid.as_deref() {
            let r = shell_image(a, true, size);
            steps.push(format!("AppsFolder\\{a}: {}", if r.is_some() { "есть" } else { "нет" }));
            if r.is_some() {
                return r;
            }
        }
        if path.to_lowercase().contains("\\windowsapps\\") {
            match package_info(path) {
                Some((pkg_aumid, logo)) => {
                    let r = shell_image(&pkg_aumid, true, size);
                    steps.push(format!("пакет {pkg_aumid}: {}", if r.is_some() { "есть" } else { "нет" }));
                    if r.is_some() {
                        return r;
                    }
                    let family = pkg_aumid.split('!').next().unwrap_or_default().to_string();
                    let found = apps_folder_find(&family);
                    steps.push(format!("поиск в «Пуске» по {family}: {found:?}"));
                    if let Some(f) = found {
                        if let Some(r) = shell_image(&f, true, size) {
                            return Some(r);
                        }
                        steps.push("у найденного нет картинки".into());
                    }
                    steps.push(format!("логотип: {logo:?}"));
                    if let Some(l) = logo {
                        match image::open(&l) {
                            Ok(img) => {
                                let img = img.thumbnail(size as u32, size as u32).to_rgba8();
                                return Some((img.width(), img.height(), img.into_raw()));
                            }
                            Err(e) => steps.push(format!("логотип не открылся: {e}")),
                        }
                    }
                }
                None => {
                    // Манифест не прочитался: семейство всё равно можно собрать из имени папки.
                    steps.push("AppxManifest.xml не прочитан".into());
                    if let Some(family) = package_family(path) {
                        let found = apps_folder_find(&family);
                        steps.push(format!("поиск в «Пуске» по {family}: {found:?}"));
                        if let Some(r) = found.and_then(|f| shell_image(&f, true, size)) {
                            return Some(r);
                        }
                    }
                }
            }
        }
        if !path.is_empty() {
            if let Some(r) = icon_rgba(path, size) {
                return Some(r);
            }
            steps.push("иконки в exe нет или нет доступа".into());
            if let Some(r) = shell_image(path, false, size) {
                return Some(r);
            }
            steps.push("оболочка по пути: нет".into());
        }
        let r = hwnd.and_then(window_icon_rgba);
        if r.is_none() && hwnd.is_some() {
            steps.push("иконки окна нет".into());
        }
        r
    }

    pub fn app_icon_rgba(path: &str, hwnd: Option<isize>, aumid: Option<&str>, size: i32) -> Option<(u32, u32, Vec<u8>)> {
        app_icon_rgba_steps(path, hwnd, aumid, size, &mut vec![])
    }

    /// Семейство пакета из пути вида …\WindowsApps\Имя_Версия_Платформа__ИдИздателя\…
    fn package_family(exe: &str) -> Option<String> {
        let lower = exe.to_lowercase();
        let i = lower.find("\\windowsapps\\")?;
        let folder = exe[i + "\\windowsapps\\".len()..].split('\\').next()?;
        let name = folder.split('_').next()?;
        let publisher_id = folder.rsplit("__").next().filter(|p| *p != folder)?;
        Some(format!("{name}_{publisher_id}"))
    }

    pub fn icon_rgba(path: &str, size: i32) -> Option<(u32, u32, Vec<u8>)> {
        unsafe {
            if path.to_lowercase().ends_with(".exe") {
                let mut name = [0u16; 260];
                for (i, c) in path.encode_utf16().take(259).enumerate() {
                    name[i] = c;
                }
                let mut icons = [HICON::default(); 1];
                let mut id = 0u32;
                let n = PrivateExtractIconsW(&name, 0, size, size, Some(&mut icons), Some(&mut id), 0);
                if n > 0 && n != u32::MAX && !icons[0].is_invalid() {
                    let r = hicon_to_rgba(icons[0]);
                    let _ = DestroyIcon(icons[0]);
                    if r.is_some() {
                        return r;
                    }
                }
            }
            let p = HSTRING::from(path);
            let mut info = SHFILEINFOW::default();
            let ok = SHGetFileInfoW(
                PCWSTR(p.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if ok == 0 || info.hIcon.is_invalid() {
                return None;
            }
            let r = hicon_to_rgba(info.hIcon);
            let _ = DestroyIcon(info.hIcon);
            r
        }
    }

    /// Окна панели задач: основная (Shell_TrayWnd) и на других мониторах (Shell_SecondaryTrayWnd).
    fn taskbars() -> Vec<HWND> {
        unsafe extern "system" fn proc(h: HWND, lp: LPARAM) -> BOOL {
            unsafe {
                let mut buf = [0u16; 64];
                let n = GetClassNameW(h, &mut buf);
                let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                if class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd" {
                    (*(lp.0 as *mut Vec<HWND>)).push(h);
                }
            }
            BOOL(1)
        }
        let mut v: Vec<HWND> = vec![];
        unsafe {
            let _ = EnumWindows(Some(proc), LPARAM(&mut v as *mut _ as isize));
        }
        v
    }

    fn set_autohide(on: bool) -> bool {
        unsafe {
            let tray = FindWindowW(windows::core::w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
            let mut abd = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: tray, ..Default::default() };
            let prev = SHAppBarMessage(ABM_GETSTATE, &mut abd) as u32;
            let was = prev & 0x1 != 0; // ABS_AUTOHIDE
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: tray,
                lParam: LPARAM(if on { (prev | 0x1) as isize } else { (prev & !0x1) as isize }),
                ..Default::default()
            };
            SHAppBarMessage(ABM_SETSTATE, &mut abd);
            was
        }
    }

    /// Прямоугольники монитора и рабочей области для окна.
    fn monitor_of(h: HWND) -> Option<(RECT, RECT)> {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        unsafe {
            let m = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(m, &mut mi).as_bool().then_some((mi.rcMonitor, mi.rcWork))
        }
    }

    /// Прячет панель задач на всех мониторах. Стабильный способ: включаем штатное автоскрытие Windows
    /// (тогда Windows сама отдаёт всё место окнам, ничего не надо подстраивать), а сами окна панелей
    /// держим видимыми, но пустыми и прозрачными, чтобы панель не выезжала при наведении снизу.
    /// Возвращает, было ли автоскрытие включено до нас (его вернём при выходе).
    pub fn taskbar_hide() -> bool {
        let was = autohide_on();
        if !was {
            set_autohide(true);
        }
        let bars = taskbars();
        tracing::info!(
            "панелей задач найдено: {} ({}); автоскрытие было {}, включаю",
            bars.len(),
            bars.iter().map(|h| format!("{:?} {}{}", h.0, if is_secondary(*h) { "вторая, " } else { "основная, " }, monitor_name(*h))).collect::<Vec<_>>().join("; "),
            was
        );
        reassert_taskbar_hidden_now();
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            for h in taskbars() {
                tracing::info!("после включения автоскрытия: {} {}", if is_secondary(h) { "вторая" } else { "основная" }, secondary_state(h));
            }
        });
        was
    }

    fn autohide_on() -> bool {
        unsafe {
            let tray = FindWindowW(windows::core::w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
            let mut abd = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: tray, ..Default::default() };
            SHAppBarMessage(ABM_GETSTATE, &mut abd) as u32 & 0x1 != 0
        }
    }

    /// Хотим ли мы сейчас держать панель задач спрятанной.
    static HIDE_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static GUARD_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    fn is_taskbar(h: HWND) -> bool {
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut buf) };
        let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd"
    }

    fn monitor_name(h: HWND) -> String {
        monitor_of(h).map(|(m, _)| format!("монитор {}x{} в {},{}", m.right - m.left, m.bottom - m.top, m.left, m.top)).unwrap_or_default()
    }

    /// Панели, которые не прячем, а делаем невидимыми (вторая — всегда, основная — если Проводник с нами спорит).
    static CLOAKED: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashSet<isize>>> = std::sync::LazyLock::new(Default::default);

    fn is_secondary(h: HWND) -> bool {
        let mut buf = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize]) == "Shell_SecondaryTrayWnd"
    }

    /// Панель на втором мониторе Проводник показывает снова и снова, когда курсор на другом
    /// мониторе, поэтому её не прячем, а делаем пустой формы: окно «видно» (Проводнику не с чем
    /// спорить, мигания нет), но не рисуется и пропускает клики.
    fn cloak_secondary(h: HWND) {
        use windows::Win32::Graphics::Gdi::{CreateRectRgn, GetWindowRgn, SetWindowRgn, NULLREGION};
        unsafe {
            let probe = CreateRectRgn(0, 0, 0, 0);
            let kind = GetWindowRgn(h, probe);
            let _ = DeleteObject(HGDIOBJ(probe.0));
            if kind != NULLREGION {
                // При успехе система сама владеет областью.
                let ok = SetWindowRgn(h, Some(CreateRectRgn(0, 0, 0, 0)), true);
                tracing::info!("панель задач {:?} ({}): делаю невидимой, без скрытия окна — {}", h.0, monitor_name(h), if ok != 0 { "готово" } else { "не вышло" });
            }
            // Вдобавок полная прозрачность: на Windows 11 содержимое панели рисует композитор,
            // и одной формы окна может не хватить.
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if ex & WS_EX_LAYERED.0 as isize == 0 {
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
            }
            let mut alpha = 255u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            let got = GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags)).is_ok();
            if !got || alpha != 0 || flags.0 & LWA_ALPHA.0 == 0 {
                let ok = SetLayeredWindowAttributes(h, windows::Win32::Foundation::COLORREF(0), 0, LWA_ALPHA).is_ok();
                tracing::info!("панель задач {:?} ({}): прозрачность 0 — {}", h.0, monitor_name(h), if ok { "готово" } else { "не вышло" });
            }
            if !IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_SHOWNA);
            }
        }
    }

    fn uncloak_secondary(h: HWND) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::SetWindowRgn(h, None, true);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if ex & WS_EX_LAYERED.0 as isize != 0 {
                let _ = SetLayeredWindowAttributes(h, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as isize));
            }
        }
    }

    /// Что сейчас со второй панелью: видимость, стили, прозрачность, форма, место.
    fn secondary_state(h: HWND) -> String {
        use windows::Win32::Graphics::Gdi::{CreateRectRgn, GetWindowRgn};
        unsafe {
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            let probe = CreateRectRgn(0, 0, 0, 0);
            let kind = GetWindowRgn(h, probe);
            let _ = DeleteObject(HGDIOBJ(probe.0));
            let mut alpha = 255u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            let layered = GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags)).is_ok();
            let mut cloak = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloak as *mut _ as *mut _, 4);
            let work = monitor_of(h).map(|(_, w)| format!("{},{}–{},{}", w.left, w.top, w.right, w.bottom)).unwrap_or_default();
            format!(
                "видна={} стиль={:#x} доп.стиль={:#x} прозрачность={} форма={} место={},{} {}x{} скрыта_DWM={} рабочая_область={work}",
                IsWindowVisible(h).as_bool(),
                GetWindowLongPtrW(h, GWL_STYLE),
                GetWindowLongPtrW(h, GWL_EXSTYLE),
                if layered { alpha.to_string() } else { "нет".into() },
                match kind.0 { 1 => "пустая", 2 | 3 => "задана", _ => "нет" },
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                cloak
            )
        }
    }

    const ADV_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced";

    /// Настройка Windows «Показывать панель задач на всех дисплеях» (HKCU, MMTaskbarEnabled).
    /// None — значения нет (Windows тогда считает, что включено).
    pub fn mm_taskbar_get() -> Option<u32> {
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let mut v = 0u32;
        let mut n = 4u32;
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(ADV_KEY), &HSTRING::from("MMTaskbarEnabled"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut n)) };
        (r.0 == 0).then_some(v)
    }

    pub fn mm_taskbar_set(v: Option<u32>) -> bool {
        use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD};
        let r = unsafe {
            match v {
                Some(v) => RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(ADV_KEY), &HSTRING::from("MMTaskbarEnabled"), REG_DWORD.0, Some(&v as *const u32 as *const _), 4),
                None => RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(ADV_KEY), &HSTRING::from("MMTaskbarEnabled")),
            }
        };
        // Сообщаем Проводнику, что настройки панели поменялись.
        let name = HSTRING::from("TraySettings");
        unsafe {
            let _ = SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(name.as_ptr() as isize), SMTO_ABORTIFHUNG, 3000, None);
        }
        r.0 == 0 || (v.is_none() && r.0 == 2)
    }

    pub fn monitor_count() -> i32 {
        unsafe { GetSystemMetrics(SM_CMONITORS) }
    }

    pub fn has_secondary_taskbar() -> bool {
        taskbars().into_iter().any(is_secondary)
    }

    /// Перезапуск Проводника — только по кнопке. Если Windows сама его не поднимет, запускаем.
    pub fn restart_explorer() {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill").args(["/f", "/im", "explorer.exe"]).creation_flags(NO_WINDOW).status();
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(250));
            if unsafe { FindWindowW(windows::core::w!("Shell_TrayWnd"), PCWSTR::null()) }.is_ok() {
                return;
            }
        }
        let _ = std::process::Command::new("explorer.exe").spawn();
    }

    static SEC_LAST: std::sync::LazyLock<parking_lot::Mutex<(std::collections::HashMap<isize, String>, u64, u32)>> =
        std::sync::LazyLock::new(Default::default);

    /// Вызывается часто, пока панель спрятана: пишет в лог каждое изменение второй панели
    /// (не больше 60 строк в минуту) и сразу снова делает её невидимой.
    pub fn watch_secondary() {
        if !HIDE_WANTED.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        for h in taskbars() {
            let st = secondary_state(h);
            let changed = {
                let mut g = SEC_LAST.lock();
                let now = now_ms() / 60_000;
                if g.1 != now {
                    g.1 = now;
                    g.2 = 0;
                }
                let prev = g.0.insert(h.0 as isize, st.clone());
                let changed = prev.as_deref() != Some(st.as_str());
                if changed && g.2 < 60 {
                    g.2 += 1;
                    tracing::info!("{} панель {:?}: {st}", if is_secondary(h) { "вторая" } else { "основная" }, h.0);
                }
                changed
            };
            if changed && !peeking() {
                hide_one(h);
            }
        }
    }

    /// Проводник показал панель — снова делаем её невидимой (окно не прячем, спорить не о чем).
    fn hide_one(h: HWND) {
        CLOAKED.lock().insert(h.0 as isize);
        cloak_secondary(h);
    }

    /// Ловим момент, когда Проводник показывает панель (на любом мониторе), и сразу прячем её снова —
    /// без мигания и без слепого таймера.
    fn taskbar_guard_start() {
        use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
        if GUARD_ON.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        unsafe extern "system" fn on_show(_hk: HWINEVENTHOOK, _ev: u32, h: HWND, id_object: i32, _child: i32, _thread: u32, _time: u32) {
            if id_object != 0 || h.0.is_null() || !HIDE_WANTED.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            if PEEK_UNTIL.load(std::sync::atomic::Ordering::SeqCst) > 0 {
                return;
            }
            if is_taskbar(h) {
                hide_one(h);
            }
        }
        std::thread::Builder::new()
            .name("taskbar-guard".into())
            .spawn(|| unsafe {
                // EVENT_OBJECT_SHOW = 0x8002, вне процесса, без событий нашего процесса.
                let hook = SetWinEventHook(0x8002, 0x8002, None, Some(on_show), 0, 0, 0x0000 | 0x0002);
                if hook.is_invalid() {
                    tracing::warn!("не удалось следить за панелью задач, остаётся проверка по таймеру");
                    GUARD_ON.store(false, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            })
            .ok();
    }

    fn reassert_taskbar_hidden_now() {
        HIDE_WANTED.store(true, std::sync::atomic::Ordering::SeqCst);
        taskbar_guard_start();
        // Автоскрытие могли выключить в параметрах или Проводник перезапустился — включаем снова (не чаще раза в 10 с).
        static LAST_AH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if !autohide_on() && now_ms() - LAST_AH.load(std::sync::atomic::Ordering::SeqCst) > 10_000 {
            LAST_AH.store(now_ms(), std::sync::atomic::Ordering::SeqCst);
            tracing::info!("автоскрытие панели задач выключилось — включаю снова");
            set_autohide(true);
        }
        for h in taskbars() {
            CLOAKED.lock().insert(h.0 as isize);
            cloak_secondary(h);
        }
    }

    /// Возвращает панель задач как была: показывает окна и снова оставляет под ними место.
    pub fn taskbar_show(prev_autohide: bool) {
        HIDE_WANTED.store(false, std::sync::atomic::Ordering::SeqCst);
        PEEK_UNTIL.store(0, std::sync::atomic::Ordering::SeqCst);
        CLOAKED.lock().clear();
        for h in taskbars() {
            uncloak_secondary(h);
            unsafe {
                let _ = ShowWindow(h, SW_SHOWNA);
            }
        }
        // Выключенное автоскрытие Windows сама снова отводит место под панель. Если автоскрытие уже
        // выключено (старая сборка упала), щёлкаем его туда-обратно, чтобы Windows пересчитала место.
        if !prev_autohide && !autohide_on() {
            set_autohide(true);
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        set_autohide(prev_autohide);
    }

    static PEEK_UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn now_ms() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
    }

    pub fn peeking() -> bool {
        PEEK_UNTIL.load(std::sync::atomic::Ordering::SeqCst) > 0
    }

    /// Показать настоящую панель задач на время (для трея). Прячется снова, когда фокус уходит с неё.
    pub fn taskbar_peek() {
        PEEK_UNTIL.store(now_ms() + 4000, std::sync::atomic::Ordering::SeqCst);
        for h in taskbars() {
            uncloak_secondary(h);
            unsafe {
                let _ = ShowWindow(h, SW_SHOWNA);
            }
        }
    }

    /// Фокус сейчас на панели задач или её всплывающих окнах (скрытые значки, меню значка).
    fn focus_on_taskbar() -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return false;
            }
            let mut buf = [0u16; 128];
            let n = GetClassNameW(fg, &mut buf);
            let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
            let explorer = crate::system::imp::window_pid(fg.0 as isize) == {
                let tray = FindWindowW(windows::core::w!("Shell_TrayWnd"), PCWSTR::null()).unwrap_or_default();
                crate::system::imp::window_pid(tray.0 as isize)
            };
            class.starts_with("Shell_") || class.contains("Overflow") || class.contains("NotifyIcon") || class == "#32768" || (explorer && class.contains("Xaml"))
        }
    }

    /// Проводник иногда снова показывает панель (клавиша Win, перезапуск explorer) — прячем ещё раз.
    pub fn reassert_taskbar_hidden() {
        let ord = std::sync::atomic::Ordering::SeqCst;
        if PEEK_UNTIL.load(ord) > 0 {
            if now_ms() < PEEK_UNTIL.load(ord) || focus_on_taskbar() {
                if focus_on_taskbar() {
                    PEEK_UNTIL.store(now_ms() + 1500, ord);
                }
                return;
            }
            PEEK_UNTIL.store(0, ord);
        }
        reassert_taskbar_hidden_now();
    }


    /// Прямоугольник активного окна (не нашего и не рабочего стола), если оно развёрнуто или видно.
    pub fn foreground_rect() -> Option<WinRect> {
        unsafe {
            let h = GetForegroundWindow();
            if h.0.is_null() || !is_app_window(h) || IsIconic(h).as_bool() {
                return None;
            }
            if crate::system::imp::window_pid(h.0 as isize) == std::process::id() {
                return None;
            }
            let mut r = RECT::default();
            GetWindowRect(h, &mut r).ok()?;
            Some(WinRect { left: r.left, top: r.top, right: r.right, bottom: r.bottom })
        }
    }

    /// Прямоугольники видимых окон приложений (для «полов» маскота и паузы обоев).
    pub fn window_rects() -> Vec<(isize, WinRect)> {
        let mut hs: Vec<HWND> = vec![];
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut hs as *mut _ as isize));
        }
        let own = std::process::id();
        let mut out = vec![];
        for h in hs {
            if !is_app_window(h) || unsafe { IsIconic(h).as_bool() } || crate::system::imp::window_pid(h.0 as isize) == own {
                continue;
            }
            let mut r = RECT::default();
            if unsafe { GetWindowRect(h, &mut r) }.is_ok() {
                out.push((h.0 as isize, WinRect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }));
            }
        }
        out
    }

    pub fn is_maximized_foreground() -> bool {
        unsafe {
            let h = GetForegroundWindow();
            !h.0.is_null() && is_app_window(h) && IsZoomed(h).as_bool()
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn list_windows() -> Vec<WinInfo> {
        vec![]
    }
    pub fn activate(_h: isize) {}
    pub fn close_window(_h: isize) {}
    pub fn icon_rgba(_p: &str, _s: i32) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
    pub fn app_icon_rgba(_p: &str, _h: Option<isize>, _a: Option<&str>, _s: i32) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
    pub fn app_icon_rgba_steps(_p: &str, _h: Option<isize>, _a: Option<&str>, _s: i32, _st: &mut Vec<String>) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
    pub fn window_aumid(_h: isize) -> Option<String> {
        None
    }
    pub fn taskbar_hide() -> bool {
        false
    }
    pub fn reassert_taskbar_hidden() {}
    pub fn taskbar_peek() {}
    pub fn watch_secondary() {}
    pub fn mm_taskbar_get() -> Option<u32> {
        None
    }
    pub fn mm_taskbar_set(_v: Option<u32>) -> bool {
        false
    }
    pub fn monitor_count() -> i32 {
        1
    }
    pub fn has_secondary_taskbar() -> bool {
        false
    }
    pub fn restart_explorer() {}
    pub fn peeking() -> bool {
        false
    }
    pub fn taskbar_show(_prev_autohide: bool) {}
    pub fn foreground_rect() -> Option<WinRect> {
        None
    }
    pub fn window_rects() -> Vec<(isize, WinRect)> {
        vec![]
    }
    pub fn is_maximized_foreground() -> bool {
        false
    }
}

pub use imp::*;

type IconJob = Box<dyn FnOnce() + Send>;
static ICON_THREAD: std::sync::LazyLock<parking_lot::Mutex<std::sync::mpsc::Sender<IconJob>>> = std::sync::LazyLock::new(|| {
    let (tx, rx) = std::sync::mpsc::channel::<IconJob>();
    std::thread::Builder::new()
        .name("icons".into())
        .spawn(move || {
            #[cfg(windows)]
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            }
            while let Ok(job) = rx.recv() {
                job();
            }
        })
        .ok();
    parking_lot::Mutex::new(tx)
});

fn on_icon_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    ICON_THREAD.lock().send(Box::new(move || {
        let _ = tx.send(f());
    })).ok()?;
    rx.recv_timeout(std::time::Duration::from_secs(8)).ok()
}

static ICON_CACHE: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashMap<String, (Option<String>, std::time::Instant)>>> =
    std::sync::LazyLock::new(Default::default);

fn cached(key: String, f: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Some((v, at)) = ICON_CACHE.lock().get(&key) {
        // Неудачу помним недолго: программа могла ещё не открыть окно, а файл — освободиться.
        if v.is_some() || at.elapsed().as_secs() < 60 {
            return v.clone();
        }
    }
    let v = f();
    ICON_CACHE.lock().insert(key, (v.clone(), std::time::Instant::now()));
    v
}

/// Иконка файла или программы как data:URL (с кэшем).
pub fn icon_data_url(path: &str) -> Option<String> {
    cached(path.to_lowercase(), || icon_rgba(path, 64).and_then(|(w, h, px)| rgba_to_data_url(w, h, &px)))
}

/// Иконка программы для дока с запасными путями (см. app_icon_rgba).
pub fn app_icon_data_url(path: &str, hwnd: Option<isize>, aumid: Option<&str>) -> Option<String> {
    let key = format!("app|{}|{}", path.to_lowercase(), aumid.unwrap_or(""));
    cached(key, || {
        let (p, a) = (path.to_string(), aumid.map(|s| s.to_string()));
        // Оболочка Windows надёжнее всего отдаёт картинки в отдельном потоке STA.
        let (r, steps) = on_icon_thread(move || {
            let mut steps = vec![];
            let r = app_icon_rgba_steps(&p, hwnd, a.as_deref(), 64, &mut steps);
            (r, steps)
        })
        .unwrap_or((None, vec!["поток иконок не ответил".into()]));
        let r = r.and_then(|(w, h, px)| rgba_to_data_url(w, h, &px));
        if r.is_none() {
            tracing::info!("док: не нашлось иконки для «{path}» ({aumid:?}): {}", steps.join("; "));
        }
        r
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn png_encodes() {
        let px = vec![255u8; 4 * 4 * 4];
        let url = super::rgba_to_data_url(4, 4, &px).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
    }
}
