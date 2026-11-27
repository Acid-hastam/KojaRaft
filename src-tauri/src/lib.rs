pub mod commands;
pub mod mikrotik_client;
pub mod network_monitor;
pub mod process_info;

use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

use crate::commands::*;
use crate::network_monitor::NetworkMonitor;

fn restore_and_focus_window(window: &tauri::WebviewWindow) {
    if window.is_minimized().unwrap_or(false) {
        let _ = window.unminimize();
    }
    let _ = window.show();
    let _ = window.set_focus();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mikrotik = crate::mikrotik_client::MikroTikManager::new();
    let monitor = NetworkMonitor::new(mikrotik);
    let monitor_bg = Arc::clone(&monitor);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(monitor)
        .setup(move |app| {
            let app_handle = app.handle().clone();

            // Background sampling thread (drift-compensated 1000ms tick)
            std::thread::spawn(move || {
                // Establish initial socket/interface baselines immediately
                let _ = monitor_bg.tick();
                let mut next_tick = Instant::now() + Duration::from_millis(1000);
                loop {
                    let now = Instant::now();
                    if let Some(remaining) = next_tick.checked_duration_since(now) {
                        std::thread::sleep(remaining);
                    }
                    let payload = monitor_bg.tick();
                    let _ = app_handle.emit("network-update", &payload);

                    next_tick += Duration::from_millis(1000);
                    let after = Instant::now();
                    if next_tick < after {
                        next_tick = after + Duration::from_millis(1000);
                    }
                }
            });

            // Setup System Tray
            let show_item = MenuItem::with_id(app, "show", "Show KojaRaft?!", true, None::<&str>)?;
            let reset_item = MenuItem::with_id(app, "reset", "Reset Session Stats", true, None::<&str>)?;
            let separator1 = MenuItem::with_id(app, "sep1", "---", false, None::<&str>)?;
            let update_item = MenuItem::with_id(app, "update", "Check for Updates...", true, None::<&str>)?;
            let github_item = MenuItem::with_id(app, "github", "GitHub Repository", true, None::<&str>)?;
            let separator2 = MenuItem::with_id(app, "sep2", "---", false, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            let tray_menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &reset_item,
                    &separator1,
                    &update_item,
                    &github_item,
                    &separator2,
                    &quit_item,
                ],
            )?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("KojaRaft?! - Real-Time Network Monitor")
                .menu(&tray_menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            restore_and_focus_window(&window);
                        }
                    }
                    "reset" => {
                        let monitor = app.state::<Arc<NetworkMonitor>>();
                        monitor.reset_session();
                    }
                    "update" => {
                        if let Some(window) = app.get_webview_window("main") {
                            restore_and_focus_window(&window);
                            let _ = window.emit("check-for-updates", ());
                        }
                    }
                    "github" => {
                        let _ = open_external_url("https://github.com/Acid-hastam/KojaRaft".to_string());
                    }
                    "quit" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.hide();
                        }
                        let monitor = app.state::<Arc<NetworkMonitor>>();
                        let mikrotik = monitor.mikrotik();
                        let app_handle = app.clone();
                        std::thread::spawn(move || {
                            mikrotik.cleanup_all_exit_rules();
                            app_handle.exit(0);
                        });
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let is_visible = window.is_visible().unwrap_or(false);
                            let is_minimized = window.is_minimized().unwrap_or(false);
                            if is_visible && !is_minimized {
                                let _ = window.hide();
                            } else {
                                restore_and_focus_window(&window);
                            }
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            reset_session_stats,
            get_latest_network_stats,
            is_admin_mode,
            minimize_window,
            toggle_maximize_window,
            close_window,
            hide_to_tray,
            show_window,
            restart_as_admin,
            open_external_url,
            get_mikrotik_config,
            save_mikrotik_config,
            test_mikrotik_connection,
            get_mikrotik_interfaces,
            add_ip_to_mikrotik_list,
            remove_ip_from_mikrotik_list,
            cleanup_app_mikrotik_entries,
            set_app_auto_sync_rule,
            get_app_auto_sync_rules,
            get_mikrotik_lan_devices,
            fetch_ip_api_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running KojaRaft application");
}
