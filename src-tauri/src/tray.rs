//! Значок в трее и его меню.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Настройки", true, None::<&str>)?;
    let editor = MenuItem::with_id(app, "editor", "Редактор колёс", true, None::<&str>)?;
    let explorer = MenuItem::with_id(app, "explorer", "Проводник", true, None::<&str>)?;
    let island = MenuItem::with_id(app, "island", "Показать или спрятать остров", true, None::<&str>)?;
    let lyrics = MenuItem::with_id(app, "lyrics", "Текст песни поверх экрана", true, None::<&str>)?;
    let theme = MenuItem::with_id(app, "theme", "Сменить тему", true, None::<&str>)?;
    let folder = MenuItem::with_id(app, "folder", "Открыть папку настроек", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&settings, &editor, &explorer, &sep, &island, &lyrics, &theme, &sep2, &folder, &quit])?;

    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("icon"))
        .tooltip("ShellPlus")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "settings" => crate::windows_mgr::later(app, |a| {
                let _ = crate::windows_mgr::open_settings(a, "");
            }),
            "editor" => crate::windows_mgr::later(app, |a| {
                let _ = crate::windows_mgr::open_editor(a, "");
            }),
            "explorer" => crate::windows_mgr::later(app, |a| {
                let _ = crate::windows_mgr::open_tool(a, "explorer", "");
            }),
            "island" => crate::windows_mgr::toggle_window(app, "island"),
            "lyrics" => crate::windows_mgr::toggle_lyrics(app),
            "theme" => {
                let _ = crate::commands::switch_theme(app, "theme_toggle");
            }
            "folder" => {
                let _ = crate::commands::open_config_dir();
            }
            "quit" => {
                crate::shutdown(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                crate::windows_mgr::later(tray.app_handle(), |a| {
                    let _ = crate::windows_mgr::open_settings(a, "");
                });
            }
        })
        .build(app)?;
    Ok(())
}
