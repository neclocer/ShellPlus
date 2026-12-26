
pub mod actions;
pub mod commands;
pub mod control;
pub mod gpu;
pub mod launcher;
pub mod layout;
pub mod auto;
pub mod notif;
pub mod osnotif;
pub mod filewheel;
pub mod ghost;
pub mod keeper;
pub mod telegram;
pub mod wheelvol;
pub mod profiles;
pub mod commands_ssh;
pub mod config;
pub mod desktop;
pub mod hotkeys;
pub mod mascot;
pub mod mods;
pub mod media;
pub mod net;
pub mod ssh;
pub mod secrets;
pub mod system;
pub mod tools;
pub mod tray;
pub mod update;
pub mod wallpaper;
pub mod we;
pub mod windhawk;
pub mod fsx;
pub mod sysarea;
pub mod audio;
pub mod wheels;
pub mod windows_mgr;
pub mod winutil;

use parking_lot::{Mutex, RwLock};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub struct AppState {
    pub config: RwLock<config::Config>,
    pub wheels: RwLock<Vec<Value>>,
    pub wheel_written: Mutex<HashMap<String, String>>,
    pub hotkeys: Mutex<HashMap<u32, hotkeys::Binding>>,
    pub media: media::MediaHandle,
    pub hit: Mutex<HashMap<String, windows_mgr::HitEntry>>,
    pub prev_foreground: AtomicIsize,
    pub wheel_open: AtomicBool,
    pub island_open: Mutex<bool>,
    pub island_user_hidden: AtomicBool,
    pub fullscreen: Mutex<system::FullscreenState>,
    pub weather: Mutex<Option<net::Weather>>,
    pub weather_kick: Arc<tokio::sync::Notify>,
    pub pending_section: Mutex<Option<String>>,
    pub ext: ext::Ext,
}

pub mod ext {
    #[derive(Default)]
    pub struct Ext {
        pub ssh: crate::ssh::SshState,
        pub desktop: crate::desktop::DesktopState,
        pub tools: crate::tools::ToolsState,
        pub mascot: std::sync::Arc<crate::mascot::MascotCtl>,
    }
}

fn init_logging() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let dir = config::data_dir().join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    let appender = tracing_appender::rolling::daily(&dir, "shellplus.log");
    let (nb, guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt().with_writer(nb).with_ansi(false).with_target(false).init();
    Some(guard)
}

pub fn shutdown(app: &AppHandle) {
    telegram::stop_wait();
    desktop::shutdown(app);
}

pub fn run() {
    let _log_guard = init_logging();
    tracing::info!("ShellPlus {} запускается", env!("CARGO_PKG_VERSION"));
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        tracing::error!("сбой в потоке {thread}: {info}");
        if thread == "main" {
            desktop::restore_taskbar_after_crash();
        }
    }));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tracing::info!("второй запуск программы: показываю остров и настройки");
            windows_mgr::later(app, |a| {
                a.state::<AppState>().island_user_hidden.store(false, std::sync::atomic::Ordering::SeqCst);
                windows_mgr::apply_island_visibility(a);
                let _ = windows_mgr::open_settings(a, "");
            });
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, ev| hotkeys::handle(app, sc, ev))
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            desktop::restore_taskbar_after_crash();
            let (cfg, errors) = config::Config::load();
            wheels::ensure_default();
            let media = media::start(handle.clone());
            app.manage(AppState {
                config: RwLock::new(cfg),
                wheels: RwLock::new(wheels::list()),
                wheel_written: Mutex::new(HashMap::new()),
                hotkeys: Mutex::new(HashMap::new()),
                media,
                hit: Mutex::new(HashMap::new()),
                prev_foreground: AtomicIsize::new(0),
                wheel_open: AtomicBool::new(false),
                island_open: Mutex::new(false),
                island_user_hidden: AtomicBool::new(false),
                fullscreen: Mutex::new(Default::default()),
                weather: Mutex::new(None),
                weather_kick: Arc::new(tokio::sync::Notify::new()),
                pending_section: Mutex::new(None),
                ext: Default::default(),
            });

            tray::create(&handle)?;
            hotkeys::register_all(&handle);
            windows_mgr::ensure_island(&handle)?;
            windows_mgr::ensure_wheel(&handle)?;
            commands::sync_lyrics_window(&handle);
            windows_mgr::start_hit_test(handle.clone());
            windows_mgr::start_system_watch(handle.clone());
            commands::start_weather_loop(handle.clone());
            desktop::start(&handle);
            tools::start_clipboard(&handle);
            start_config_watch(handle.clone());
            auto::start(&handle);
            osnotif::start(&handle);
            filewheel::start(&handle);
            keeper::start(&handle);
            wheelvol::start(&handle);
            telegram::autostart(&handle);
            ghost::ensure(&handle);

            if !errors.is_empty() {
                let h = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(3));
                    let _ = h.emit("config://error", errors);
                });
            }
            update::check_on_start(&handle);
            start_main_watchdog(handle.clone());
            tracing::info!("запуск завершён: остров, колесо и трей готовы");
            let first_run = !config::config_dir().join("general.toml").exists();
            if first_run {
                let g = handle.state::<AppState>().config.read().section("general");
                let _ = handle.state::<AppState>().config.write().set_section("general", g);
                let _ = windows_mgr::open_settings(&handle, "welcome");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::set_config_section,
            commands::reset_config_section,
            commands::take_pending,
            commands::list_wheels,
            commands::save_wheel,
            commands::delete_wheel,
            commands::import_wheel_text,
            commands::import_wheel_file,
            commands::export_wheel,
            commands::run_action,
            commands::wheel_run,
            commands::wheel_hide,
            commands::builtin_actions,
            commands::set_hit_rects,
            commands::set_passthrough,
            commands::open_window,
            commands::window_ready,
            commands::media_get,
            commands::media_control,
            commands::lyrics_get,
            commands::weather_get,
            commands::weather_refresh,
            commands::geo_search,
            commands::app_info,
            commands::open_config_dir,
            commands::quit_app,
            commands::js_log,
            commands::read_image_data_url,
            commands::foreground_app,
            commands::fullscreen_state,
            commands::wheel_is_open,
            commands_ssh::server_set_secret,
            commands_ssh::server_has_secret,
            commands_ssh::server_delete_secret,
            commands_ssh::server_test,
            commands_ssh::server_trust,
            commands_ssh::ssh_exec,
            commands_ssh::term_open,
            commands_ssh::term_write,
            commands_ssh::term_resize,
            commands_ssh::term_close,
            commands_ssh::sftp_list,
            commands_ssh::sftp_op,
            commands_ssh::sftp_download,
            commands_ssh::sftp_upload,
            commands_ssh::sftp_edit,
            commands_ssh::local_list,
            commands_ssh::local_op,
            commands_ssh::server_status,
            commands_ssh::servers_reset,
            desktop::dock_windows,
            desktop::window_activate,
            desktop::window_close,
            desktop::app_icon,
            desktop::open_with,
            desktop::special_folder,
            desktop::running_apps,
            tools::shot_meta,
            tools::shot_image,
            tools::clip_image_bytes,
            tools::shot_cancel,
            tools::shot_finish,
            tools::clip_list,
            tools::clip_use,
            tools::clip_edit,
            tools::clip_image,
            commands::mascot_cmd,
            commands::we_import,
            commands::we_file,
            commands::island_drag,
            commands::island_set_open,
            fsx::fs_list,
            fsx::fs_places,
            fsx::fs_thumb,
            fsx::fs_icon,
            fsx::fs_mkdir,
            fsx::fs_rename,
            fsx::fs_op,
            fsx::fs_open,
            fsx::fs_reveal,
            fsx::fs_search,
            sysarea::sys_status, desktop::taskbar_mm_status, desktop::restart_explorer,
            sysarea::sys_set_volume,
            sysarea::sys_toggle_mute,
            sysarea::sys_lang_next,
            sysarea::sys_start,
            sysarea::sys_open,
            sysarea::sys_tray,
            mods::mods_list,
            mods::mods_get,
            mods::mods_for_target,
            mods::mods_template,
            mods::mods_save,
            mods::mods_create,
            mods::mods_delete,
            mods::mods_set_enabled,
            mods::mods_set_settings,
            mods::mods_open_dir,
            windhawk::windhawk_status,
            windhawk::windhawk_mods,
            windhawk::windhawk_open,
            windhawk::windhawk_site,
            update::update_check,
            update::update_open,
            audio::audio_listen,
            profiles::profiles_list,
            profiles::profile_save,
            profiles::profile_apply,
            profiles::profile_delete,
            profiles::profile_set_meta,
            profiles::profile_starters,
            profiles::profile_export,
            profiles::profile_import,
            control::cc_status,
            control::cc_radio,
            control::cc_mic,
            control::cc_dnd,
            control::cc_brightness_get,
            control::cc_brightness_set,
            control::audio_sessions,
            control::audio_session_set,
            control::audio_devices,
            control::audio_set_default,
            control::sleep_timer_set,
            control::sleep_timer_cancel,
            control::vdesk,
            launcher::launcher_search,
            launcher::launcher_run,
            launcher::launcher_reindex,
            launcher::launcher_hide,
            notif::notif_add,
            notif::notif_list,
            notif::notif_clear,
            notif::notif_remove,
            notif::notif_read_all,
            desktop::window_thumb,
            desktop::mem_usage,
            desktop::stats_listen,
            tools::shot_pick,
            osnotif::os_notif_status,
            osnotif::os_notif_setup,
            osnotif::os_notif_remove,
            osnotif::os_notif_request,
            filewheel::file_action,
            filewheel::filewheel_hide,
            ghost::ghost_list,
            ghost::ghost_clear,
            ghost::ghost_watch,
            ghost::file_lockers,
            ghost::process_kill,
            keeper::keeper_forget,
            keeper::keeper_list,
            control::audio_app_step,
            telegram::telegram_status,
            telegram::telegram_save_keys,
            telegram::telegram_forget_keys,
            telegram::telegram_start,
            telegram::telegram_stop,
            telegram::telegram_phone,
            telegram::telegram_code,
            telegram::telegram_password,
            telegram::telegram_email,
            telegram::telegram_resend,
            telegram::telegram_logout,
            telegram::telegram_recent,
            telegram::telegram_send,
            telegram::telegram_read,
        ])
        .build(tauri::generate_context!())
        .expect("не удалось запустить ShellPlus")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested { api, code, .. } => {
                tracing::info!("запрос на выход, код {code:?}");
                if code.is_none() {
                    api.prevent_exit();
                } else {
                    shutdown(app);
                }
            }
            tauri::RunEvent::Exit => {
                tracing::info!("выход");
                shutdown(app);
            }
            tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } => {
                tracing::info!("окно {label} закрыто");
                if label == "wallpaper" {
                    wallpaper::on_destroyed(app);
                }
            }
            _ => {}
        });
}

fn start_main_watchdog(app: AppHandle) {
    std::thread::Builder::new()
        .name("watchdog".into())
        .spawn(move || {
            let mut stuck_logged = false;
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let (tx, rx) = std::sync::mpsc::channel::<()>();
                let t0 = std::time::Instant::now();
                if app.run_on_main_thread(move || {
                    let _ = tx.send(());
                }).is_err() {
                    return;
                }
                match rx.recv_timeout(Duration::from_secs(5)) {
                    Ok(()) => {
                        let ms = t0.elapsed().as_millis();
                        if stuck_logged {
                            tracing::warn!("главный поток снова отвечает");
                            stuck_logged = false;
                        } else if ms > 300 {
                            tracing::warn!("главный поток ответил с задержкой {ms} мс");
                        }
                    }
                    Err(_) => {
                        if !stuck_logged {
                            tracing::error!("главный поток не отвечает больше 5 секунд (зависание окон)");
                            stuck_logged = true;
                        }
                        let _ = rx.recv();
                    }
                }
            }
        })
        .expect("watchdog thread");
}

fn start_config_watch(app: AppHandle) {
    use notify::{RecursiveMode, Watcher};
    std::thread::Builder::new()
        .name("config-watch".into())
        .spawn(move || {
            let (tx, rx) = std::sync::mpsc::channel();
            let Ok(mut watcher) = notify::recommended_watcher(tx) else { return };
            if watcher.watch(&config::config_dir(), RecursiveMode::Recursive).is_err() {
                return;
            }
            loop {
                let Ok(first) = rx.recv() else { return };
                let mut paths: Vec<std::path::PathBuf> = vec![];
                let mut push = |ev: notify::Result<notify::Event>| {
                    if let Ok(ev) = ev {
                        for p in ev.paths {
                            if !paths.contains(&p) {
                                paths.push(p);
                            }
                        }
                    }
                };
                push(first);
                let deadline = std::time::Instant::now() + Duration::from_millis(300);
                while let Ok(ev) = rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
                    push(ev);
                }
                let mut wheels_changed = false;
                let mut sections = vec![];
                for p in paths {
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                    if ext == "wheel" {
                        let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                        let text = std::fs::read_to_string(&p).unwrap_or_default();
                        let st = app.state::<AppState>();
                        if st.wheel_written.lock().get(&id) != Some(&text) {
                            wheels_changed = true;
                        }
                    } else if ext == "toml" {
                        let res = app.state::<AppState>().config.write().reload_file(&p);
                        match res {
                            Ok(true) => {
                                if let Some(s) = p.file_stem().and_then(|s| s.to_str()) {
                                    sections.push(s.to_string());
                                }
                            }
                            Ok(false) => {}
                            Err(e) => {
                                let _ = app.emit("config://error", vec![e]);
                            }
                        }
                    }
                }
                if wheels_changed {
                    commands::reload_wheels(&app);
                }
                if !sections.is_empty() {
                    for s in &sections {
                        commands::after_section_change(&app, s);
                    }
                    commands::broadcast_config(&app);
                }
            }
        })
        .expect("config-watch thread");
}
