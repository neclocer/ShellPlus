use serde::Serialize;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

type R<T> = Result<T, String>;

pub const PACKAGE: &str = "neclocer.ShellPlus";
pub const PUBLISHER: &str = "CN=neclocer";
pub const APP_ID: &str = "ShellPlus";

static POLLING: AtomicBool = AtomicBool::new(false);

#[derive(Serialize, Default, Clone)]
pub struct OsNotifStatus {
    pub windows: bool,
    pub identity: bool,
    pub access: String,
    pub dev_mode: bool,
    pub registered: bool,
    pub polling: bool,
}

pub fn package_dir() -> std::path::PathBuf {
    crate::config::data_dir().join("package")
}

pub fn manifest_xml(version: &str) -> String {
    let v = {
        let mut parts: Vec<&str> = version.split(['.', '-']).take(3).collect();
        while parts.len() < 3 {
            parts.push("0");
        }
        format!("{}.0", parts.join("."))
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
         xmlns:uap10="http://schemas.microsoft.com/appx/manifest/uap/windows10/10"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
         IgnorableNamespaces="uap uap3 uap10 rescap">
  <Identity Name="{PACKAGE}" Publisher="{PUBLISHER}" Version="{v}" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>ShellPlus</DisplayName>
    <PublisherDisplayName>neclocer</PublisherDisplayName>
    <Logo>Assets\logo.png</Logo>
    <uap10:AllowExternalContent>true</uap10:AllowExternalContent>
  </Properties>
  <Resources>
    <Resource Language="ru-ru" />
  </Resources>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
    <uap3:Capability Name="userNotificationListener" />
  </Capabilities>
  <Applications>
    <Application Id="{APP_ID}" Executable="shellplus.exe" uap10:TrustLevel="mediumIL" uap10:RuntimeBehavior="win32App">
      <uap:VisualElements DisplayName="ShellPlus" Description="ShellPlus" BackgroundColor="transparent" Square150x150Logo="Assets\logo.png" Square44x44Logo="Assets\logo.png" AppListEntry="none" />
    </Application>
  </Applications>
</Package>
"#
    )
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(windows)]
fn powershell(code: &str) -> R<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {code}")])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() || (!err.is_empty() && err.contains("Exception")) {
        return Err(if err.is_empty() { "PowerShell вернул ошибку".into() } else { err.lines().take(4).collect::<Vec<_>>().join(" ") });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(not(windows))]
fn powershell(_code: &str) -> R<String> {
    Err("Только в Windows".into())
}

pub fn setup() -> R<()> {
    let dir = package_dir();
    std::fs::create_dir_all(dir.join("Assets")).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("Assets").join("logo.png"), include_bytes!("../icons/128x128.png")).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("AppxManifest.xml"), manifest_xml(env!("CARGO_PKG_VERSION"))).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_dir = exe.parent().ok_or("Папка программы не найдена")?;
    if exe.file_name().and_then(|n| n.to_str()).map(|n| n.to_lowercase()) != Some("shellplus.exe".into()) {
        return Err("Файл программы должен называться shellplus.exe".into());
    }
    let code = format!(
        "Get-AppxPackage -Name {pkg} | Remove-AppxPackage -ErrorAction SilentlyContinue; Add-AppxPackage -Register {m} -ExternalLocation {d} -ErrorAction Stop",
        pkg = ps_quote(PACKAGE),
        m = ps_quote(&dir.join("AppxManifest.xml").display().to_string()),
        d = ps_quote(&exe_dir.display().to_string())
    );
    powershell(&code).map(|_| ())
}

pub fn remove() -> R<()> {
    powershell(&format!("Get-AppxPackage -Name {} | Remove-AppxPackage -ErrorAction Stop", ps_quote(PACKAGE))).map(|_| ())
}

#[cfg(windows)]
mod imp {
    use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
    use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};

    pub fn identity() -> bool {
        use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
        let mut len = 0u32;
        let r = unsafe { GetCurrentPackageFullName(&mut len, None) };
        r.0 != 15700
    }

    pub fn dev_mode() -> bool {
        use windows::core::HSTRING;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};
        let mut v = 0u32;
        let mut n = 4u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &HSTRING::from("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AppModelUnlock"),
                &HSTRING::from("AllowDevelopmentWithoutDevLicense"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut v as *mut u32 as *mut _),
                Some(&mut n),
            )
        };
        r.is_ok() && v == 1
    }

    pub fn access() -> String {
        if !identity() {
            return "no_identity".into();
        }
        match UserNotificationListener::Current().and_then(|l| l.GetAccessStatus()) {
            Ok(s) if s == UserNotificationListenerAccessStatus::Allowed => "allowed".into(),
            Ok(s) if s == UserNotificationListenerAccessStatus::Denied => "denied".into(),
            Ok(_) => "unspecified".into(),
            Err(e) => format!("error: {e}"),
        }
    }

    pub fn request_op() -> windows::core::Result<windows_future::IAsyncOperation<UserNotificationListenerAccessStatus>> {
        UserNotificationListener::Current()?.RequestAccessAsync()
    }

    pub struct Item {
        pub id: u32,
        pub app: String,
        pub title: String,
        pub body: String,
    }

    pub fn list() -> windows::core::Result<Vec<Item>> {
        let l = UserNotificationListener::Current()?;
        let v = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
        let mut out = vec![];
        for i in 0..v.Size()? {
            let Ok(n) = v.GetAt(i) else { continue };
            let id = n.Id().unwrap_or(0);
            let app = n.AppInfo().and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).map(|h| h.to_string()).unwrap_or_default();
            let mut texts: Vec<String> = vec![];
            if let Ok(b) = n.Notification().and_then(|x| x.Visual()).and_then(|vis| vis.GetBinding(&KnownNotificationBindings::ToastGeneric()?)) {
                if let Ok(els) = b.GetTextElements() {
                    for k in 0..els.Size().unwrap_or(0) {
                        if let Ok(t) = els.GetAt(k).and_then(|e| e.Text()) {
                            let s = t.to_string();
                            if !s.trim().is_empty() {
                                texts.push(s);
                            }
                        }
                    }
                }
            }
            let title = texts.first().cloned().unwrap_or_default();
            let body = texts.iter().skip(1).cloned().collect::<Vec<_>>().join("\n");
            out.push(Item { id, app, title, body });
        }
        Ok(out)
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn identity() -> bool {
        false
    }
    pub fn dev_mode() -> bool {
        false
    }
    pub fn access() -> String {
        "no_identity".into()
    }
}

pub fn status() -> OsNotifStatus {
    OsNotifStatus {
        windows: cfg!(windows),
        identity: imp::identity(),
        access: imp::access(),
        dev_mode: imp::dev_mode(),
        registered: package_dir().join("AppxManifest.xml").exists(),
        polling: POLLING.load(Ordering::SeqCst),
    }
}

pub fn start(app: &AppHandle) {
    #[cfg(windows)]
    {
        if !imp::identity() || imp::access() != "allowed" {
            return;
        }
        if POLLING.swap(true, Ordering::SeqCst) {
            return;
        }
        let app = app.clone();
        std::thread::Builder::new()
            .name("os-notifications".into())
            .spawn(move || {
                let mut seen: std::collections::HashSet<u32> = imp::list().map(|v| v.into_iter().map(|i| i.id).collect()).unwrap_or_default();
                tracing::info!("уведомления Windows: слушаю, уже есть {}", seen.len());
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    if !app.state::<crate::AppState>().config.read().get("general", "os_notifications").as_bool().unwrap_or(true) {
                        continue;
                    }
                    let Ok(list) = imp::list() else { continue };
                    let ids: std::collections::HashSet<u32> = list.iter().map(|i| i.id).collect();
                    for it in list {
                        if seen.contains(&it.id) {
                            continue;
                        }
                        let title = match (it.app.is_empty(), it.title.is_empty()) {
                            (false, false) => format!("{}: {}", it.app, it.title),
                            (false, true) => it.app.clone(),
                            _ => it.title.clone(),
                        };
                        let _ = app.emit("island://notify", json!({"kind": "os", "icon": "BellRing", "title": title, "body": it.body}));
                    }
                    seen = ids;
                }
            })
            .ok();
    }
    #[cfg(not(windows))]
    let _ = app;
}

#[tauri::command]
pub async fn os_notif_status() -> OsNotifStatus {
    tauri::async_runtime::spawn_blocking(status).await.unwrap_or_default()
}

#[tauri::command]
pub async fn os_notif_setup() -> R<String> {
    tauri::async_runtime::spawn_blocking(setup).await.map_err(|e| e.to_string())??;
    Ok("Пакет зарегистрирован. Перезапусти ShellPlus, чтобы Windows выдала ему доступ.".into())
}

#[tauri::command]
pub async fn os_notif_remove() -> R<()> {
    tauri::async_runtime::spawn_blocking(remove).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn os_notif_request(app: AppHandle) -> R<String> {
    #[cfg(windows)]
    {
        if !imp::identity() {
            return Err("Сначала зарегистрируй пакет и перезапусти ShellPlus".into());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(imp::request_op().map_err(|e| e.to_string()));
        })
        .map_err(|e| e.to_string())?;
        let op = rx.recv().map_err(|e| e.to_string())??;
        let st = tauri::async_runtime::spawn_blocking(move || op.join().map_err(|e| e.to_string())).await.map_err(|e| e.to_string())??;
        let a = imp::access();
        if a == "allowed" {
            start(&app);
            Ok("Доступ есть".into())
        } else {
            let _ = st;
            Err("Windows не дала доступ. Включи его в Параметры → Конфиденциальность → Уведомления".into())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Только в Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_has_identity_and_capability() {
        let m = manifest_xml("0.1.0");
        assert!(m.contains(r#"Name="neclocer.ShellPlus""#));
        assert!(m.contains(r#"Version="0.1.0.0""#));
        assert!(m.contains("userNotificationListener"));
        assert!(m.contains(r#"Executable="shellplus.exe""#));
        assert!(manifest_xml("2.3").contains(r#"Version="2.3.0.0""#));
        assert!(manifest_xml("1.2.3-beta").contains(r#"Version="1.2.3.0""#));
    }

    #[test]
    fn quoting() {
        assert_eq!(ps_quote("C:\\it's"), "'C:\\it''s'");
    }
}
