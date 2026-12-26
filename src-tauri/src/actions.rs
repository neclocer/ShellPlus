
use crate::system::{self, imp};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    None,
    Launch {
        path: String,
        #[serde(default)]
        args: String,
        #[serde(default)]
        admin: bool,
    },
    Open {
        path: String,
    },
    Url {
        url: String,
    },
    Hotkey {
        keys: String,
    },
    Text {
        text: String,
    },
    Script {
        #[serde(default = "default_shell")]
        shell: String,
        code: String,
        #[serde(default)]
        hidden: bool,
    },
    ServerCommand {
        server: String,
        command: String,
        #[serde(default)]
        show_output: bool,
    },
    Builtin {
        name: String,
        #[serde(default)]
        arg: Option<String>,
    },
    Chain {
        steps: Vec<ChainStep>,
    },
    Submenu,
}

fn default_shell() -> String {
    "powershell".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChainStep {
    pub action: Action,
    #[serde(default)]
    pub delay_ms: u64,
}

impl Action {
    pub fn needs_focus(&self) -> bool {
        match self {
            Action::Hotkey { .. } | Action::Text { .. } => true,
            Action::Chain { steps } => steps.iter().any(|s| s.action.needs_focus()),
            _ => false,
        }
    }
}

pub const BUILTINS: &[(&str, &str)] = &[
    ("media_toggle", "Пауза / играть"),
    ("media_next", "Следующий трек"),
    ("media_prev", "Предыдущий трек"),
    ("theme_toggle", "Сменить тему"),
    ("theme_light", "Светлая тема"),
    ("theme_dark", "Тёмная тема"),
    ("open_settings", "Открыть настройки"),
    ("open_editor", "Редактор колёс"),
    ("island_toggle", "Показать или спрятать остров"),
    ("lyrics_toggle", "Текст песни поверх экрана"),
    ("timer", "Таймер (минуты в параметре)"),
    ("lock", "Заблокировать"),
    ("sleep", "Сон"),
    ("restart", "Перезагрузка"),
    ("shutdown", "Выключение"),
    ("volume_up", "Громче"),
    ("volume_down", "Тише"),
    ("mute", "Звук вкл/выкл"),
    ("brightness_up", "Ярче"),
    ("brightness_down", "Темнее"),
    ("screenshot", "Скриншот области"),
    ("screenshot_full", "Скриншот всего экрана"),
    ("clipboard", "История буфера"),
    ("terminal", "SSH-терминал"),
    ("files", "Файлы серверов"),
    ("explorer", "Проводник ShellPlus"),
    ("dock_toggle", "Показать или спрятать док"),
    ("widgets_edit", "Правка виджетов"),
    ("wallpaper_toggle", "Живые обои вкл/выкл"),
    ("mascot_toggle", "Маскот вкл/выкл"),
    ("launcher", "Поиск программ"),
    ("profile", "Включить профиль (имя в параметре)"),
    ("profile_next", "Следующий профиль"),
    ("dnd_toggle", "Не беспокоить вкл/выкл"),
    ("mic_toggle", "Микрофон вкл/выкл"),
    ("color_picker", "Пипетка: цвет с экрана"),
    ("sleep_timer", "Таймер сна (минуты в параметре)"),
    ("control_center", "Пункт управления на острове"),
    ("notifications", "Центр уведомлений"),
    ("desktop_next", "Следующий рабочий стол"),
    ("desktop_prev", "Предыдущий рабочий стол"),
    ("desktop_new", "Новый рабочий стол"),
    ("task_view", "Все окна и рабочие столы"),
    ("ghost_monitor", "Монитор: мелькнувшие окна и кто держит файл"),
    ("snap_left", "Окно: левая половина"),
    ("snap_right", "Окно: правая половина"),
    ("snap_top", "Окно: верхняя половина"),
    ("snap_bottom", "Окно: нижняя половина"),
    ("snap_tl", "Окно: левая верхняя четверть"),
    ("snap_tr", "Окно: правая верхняя четверть"),
    ("snap_bl", "Окно: левая нижняя четверть"),
    ("snap_br", "Окно: правая нижняя четверть"),
    ("snap_left_third", "Окно: левая треть"),
    ("snap_center_third", "Окно: средняя треть"),
    ("snap_right_third", "Окно: правая треть"),
    ("snap_left_two_thirds", "Окно: две трети слева"),
    ("snap_right_two_thirds", "Окно: две трети справа"),
    ("snap_center", "Окно: по центру"),
    ("snap_almost", "Окно: почти на весь экран"),
    ("snap_maximize", "Окно: развернуть"),
    ("snap_next_monitor", "Окно: на другой монитор"),
];

pub async fn run(app: &AppHandle, action: Action) -> Result<String, String> {
    match action {
        Action::None | Action::Submenu => Ok(String::new()),
        Action::Launch { path, args, admin } => {
            let dir = std::path::Path::new(&path).parent().map(|p| p.display().to_string()).unwrap_or_default();
            imp::shell_execute(&path, &args, if admin { "runas" } else { "open" }, &dir, true)?;
            Ok(String::new())
        }
        Action::Open { path } => {
            if std::path::Path::new(&path).is_dir() && app.state::<crate::AppState>().config.read().get_bool("general", "own_explorer") {
                return crate::windows_mgr::open_tool(app, "explorer", &path).map(|_| String::new()).map_err(|e| e.to_string());
            }
            imp::shell_execute(&path, "", "open", "", true).map(|_| String::new())
        }
        Action::Url { url } => {
            let url = if url.contains("://") { url } else { format!("https://{url}") };
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err("Поддерживаются только адреса http и https".into());
            }
            imp::shell_execute(&url, "", "open", "", true).map(|_| String::new())
        }
        Action::Hotkey { keys } => {
            let combo = system::parse_combo(&keys)?;
            imp::release_modifiers();
            tokio::time::sleep(Duration::from_millis(40)).await;
            imp::send_combo(&combo).map(|_| String::new())
        }
        Action::Text { text } => {
            imp::release_modifiers();
            tokio::time::sleep(Duration::from_millis(40)).await;
            imp::type_text(&text).map(|_| String::new())
        }
        Action::Script { shell, code, hidden } => imp::run_script(&shell, &code, hidden).map(|_| String::new()),
        Action::ServerCommand { server, command, show_output } => {
            let out = crate::ssh::run_command(app, &server, &command).await?;
            if show_output {
                let _ = app.emit(
                    "island://notify",
                    serde_json::json!({"kind": "server", "title": server, "body": tail(&out, 400)}),
                );
            }
            Ok(out)
        }
        Action::Builtin { name, arg } => builtin(app, &name, arg.as_deref()).await,
        Action::Chain { steps } => {
            let mut last = String::new();
            for step in steps {
                if step.delay_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(step.delay_ms.min(60_000))).await;
                }
                if matches!(step.action, Action::Chain { .. }) {
                    return Err("Цепочка внутри цепочки не поддерживается".into());
                }
                last = Box::pin(run(app, step.action)).await?;
            }
            Ok(last)
        }
    }
}

fn tail(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= n { s.to_string() } else { chars[chars.len() - n..].iter().collect() }
}

async fn builtin(app: &AppHandle, name: &str, arg: Option<&str>) -> Result<String, String> {
    let media = |cmd: crate::media::MediaCmd| {
        let st = app.state::<crate::AppState>();
        st.media.tx.send(cmd).map_err(|e| e.to_string())
    };
    match name {
        "media_toggle" => media(crate::media::MediaCmd::Toggle)?,
        "media_next" => media(crate::media::MediaCmd::Next)?,
        "media_prev" => media(crate::media::MediaCmd::Prev)?,
        "theme_toggle" | "theme_light" | "theme_dark" => crate::commands::switch_theme(app, name)?,
        "open_settings" => crate::windows_mgr::open_settings(app, arg.unwrap_or("")).map_err(|e| e.to_string())?,
        "open_editor" => crate::windows_mgr::open_editor(app, arg.unwrap_or("")).map_err(|e| e.to_string())?,
        "island_toggle" => crate::windows_mgr::toggle_window(app, "island"),
        "lyrics_toggle" => crate::windows_mgr::toggle_lyrics(app),
        "timer" => {
            let minutes: f64 = arg.and_then(|a| a.trim().replace(',', ".").parse().ok()).unwrap_or(25.0);
            let _ = app.emit("island://timer", serde_json::json!({"minutes": minutes}));
        }
        "lock" => imp::lock()?,
        "sleep" => imp::sleep()?,
        "restart" => imp::shutdown(true)?,
        "shutdown" => imp::shutdown(false)?,
        "volume_up" => system::volume("up")?,
        "volume_down" => system::volume("down")?,
        "mute" => system::volume("mute")?,
        "brightness_up" => system::brightness(10)?,
        "brightness_down" => system::brightness(-10)?,
        "screenshot" => crate::tools::start_screenshot(app, "region").await?,
        "screenshot_full" => crate::tools::start_screenshot(app, "full").await?,
        "clipboard" => crate::windows_mgr::open_clipboard(app).map_err(|e| e.to_string())?,
        "terminal" => crate::windows_mgr::open_tool(app, "terminal", arg.unwrap_or("")).map_err(|e| e.to_string())?,
        "files" => crate::windows_mgr::open_tool(app, "files", arg.unwrap_or("")).map_err(|e| e.to_string())?,
        "explorer" => crate::windows_mgr::open_tool(app, "explorer", arg.unwrap_or("")).map_err(|e| e.to_string())?,
        "dock_toggle" => crate::commands::toggle_section_flag(app, "dock", "enabled")?,
        "widgets_edit" => crate::commands::toggle_section_flag(app, "widgets", "edit")?,
        "wallpaper_toggle" => crate::commands::toggle_section_flag(app, "wallpaper", "enabled")?,
        "mascot_toggle" => crate::commands::toggle_section_flag(app, "mascot", "enabled")?,
        "launcher" => crate::windows_mgr::toggle_launcher(app).map_err(|e| e.to_string())?,
        "profile" => {
            crate::profiles::apply_by_name_or_id(app, arg.unwrap_or(""))?;
        }
        "profile_next" => {
            crate::profiles::next(app)?;
        }
        "dnd_toggle" => {
            let on = app.state::<crate::AppState>().config.read().get_bool("general", "dnd");
            crate::control::set_dnd(app, !on)?;
        }
        "mic_toggle" => {
            let muted = crate::control::mic_muted().unwrap_or(false);
            crate::control::set_mic(!muted)?;
            let _ = app.emit("island://notify", serde_json::json!({"kind": "mic", "icon": if muted { "Mic" } else { "MicOff" }, "title": if muted { "Микрофон включён" } else { "Микрофон выключен" }}));
        }
        "color_picker" => crate::tools::start_screenshot(app, "pick").await?,
        "sleep_timer" => {
            let minutes: f64 = arg.and_then(|a| a.trim().replace(',', ".").parse().ok()).unwrap_or(30.0);
            crate::control::start_sleep_timer(app, minutes, "sleep")?;
        }
        "control_center" => crate::windows_mgr::open_island_tab(app, "control"),
        "notifications" => crate::windows_mgr::open_island_tab(app, "notifications"),
        "ghost_monitor" => crate::windows_mgr::open_tool(app, "ghost", arg.unwrap_or("")).map_err(|e| e.to_string())?,
        "desktop_next" => crate::control::virtual_desktop("next")?,
        "desktop_prev" => crate::control::virtual_desktop("prev")?,
        "desktop_new" => crate::control::virtual_desktop("new")?,
        "task_view" => crate::control::virtual_desktop("view")?,
        other if other.starts_with("snap_") => crate::layout::snap_foreground(app, &other["snap_".len()..])?,
        other => return Err(format!("Неизвестное встроенное действие {other}")),
    }
    Ok(String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_json_shape() {
        let a: Action = serde_json::from_str(r#"{"type":"launch","path":"C:\\a.exe"}"#).unwrap();
        assert!(matches!(a, Action::Launch { admin: false, .. }));
        let c: Action = serde_json::from_str(
            r#"{"type":"chain","steps":[{"action":{"type":"hotkey","keys":"Ctrl+C"},"delay_ms":100},{"action":{"type":"url","url":"x.com"}}]}"#,
        )
        .unwrap();
        assert!(c.needs_focus());
        let s: Action = serde_json::from_str(r#"{"type":"script","code":"echo 1"}"#).unwrap();
        assert!(matches!(s, Action::Script { ref shell, .. } if shell == "powershell"));
    }
}
