//! Проверка обновлений. ShellPlus смотрит манифест по адресу из настроек (general.update_url),
//! сравнивает версию и, если есть новее, сообщает и даёт открыть страницу загрузки. Сам ничего
//! не скачивает и не запускает: установку делает пользователь. Так безопаснее, и работает это
//! и с GitHub Releases, и с любым своим хостингом.
//!
//! Манифест — простой JSON:
//! ```json
//! { "version": "0.2.0", "url": "https://.../ShellPlus-0.2.0.zip", "notes": "что нового", "sha256": "" }
//! ```

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub url: String,
    pub notes: String,
    /// Что пошло не так при проверке, если проверка не удалась.
    pub error: String,
}

const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Сравнение версий вида 1.2.3: новее ли b, чем a.
fn is_newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim().trim_start_matches('v').split('.').map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)).collect()
    };
    let (a, b) = (parse(a), parse(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if y != x {
            return y > x;
        }
    }
    false
}

fn update_url(app: &AppHandle) -> String {
    app.state::<crate::AppState>().config.read().get("general", "update_url").as_str().unwrap_or("").trim().to_string()
}

async fn fetch(url: &str) -> Result<UpdateInfo, String> {
    if url.is_empty() {
        return Err("адрес обновлений не задан".into());
    }
    if !url.starts_with("https://") {
        return Err("адрес обновлений должен быть https".into());
    }
    let c = crate::net::client();
    let resp = c.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("сервер ответил {}", resp.status().as_u16()));
    }
    let v: Value = resp.json().await.map_err(|e| e.to_string())?;
    let latest = v.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if latest.is_empty() {
        return Err("в манифесте нет поля version".into());
    }
    Ok(UpdateInfo {
        current: CURRENT.to_string(),
        latest: latest.clone(),
        newer: is_newer(CURRENT, &latest),
        url: v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        notes: v.get("notes").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        error: String::new(),
    })
}

/// Проверить обновления по запросу (кнопка в настройках).
#[tauri::command]
pub async fn update_check(app: AppHandle) -> UpdateInfo {
    let url = update_url(&app);
    match fetch(&url).await {
        Ok(info) => info,
        Err(e) => UpdateInfo { current: CURRENT.into(), latest: CURRENT.into(), newer: false, url: String::new(), notes: String::new(), error: e },
    }
}

/// Открыть страницу загрузки в браузере. Адрес — из манифеста (https), ничего не запускаем сами.
#[tauri::command]
pub async fn update_open(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("ссылка должна быть https".into());
    }
    crate::system::imp::shell_execute(&url, "", "open", "", true)
}

/// Фоновая проверка при запуске, если включено в настройках. Нашла новее — сообщает на острове.
pub fn check_on_start(app: &AppHandle) {
    let on = app.state::<crate::AppState>().config.read().get("general", "auto_update_check").as_bool().unwrap_or(true);
    if !on {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        let url = update_url(&app);
        if url.is_empty() {
            return;
        }
        match fetch(&url).await {
            Ok(info) if info.newer => {
                tracing::info!("обновление: доступна версия {} (сейчас {})", info.latest, info.current);
                let _ = app.emit("island://notify", serde_json::json!({
                    "kind": "update",
                    "title": format!("Доступно обновление {}", info.latest),
                    "body": "Открой «О программе» в настройках"
                }));
                let _ = app.emit("update://available", &info);
            }
            Ok(_) => {}
            Err(e) => tracing::info!("обновление: проверка не удалась ({e})"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::is_newer;
    #[test]
    fn compares_versions() {
        assert!(is_newer("0.1.0", "0.2.0"));
        assert!(is_newer("0.1.0", "0.1.1"));
        assert!(is_newer("1.9.0", "1.10.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v0.1.0", "v0.1.1"));
    }
}
