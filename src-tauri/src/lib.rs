pub mod commands;
pub mod mikrotik_client;
pub mod network_monitor;
pub mod process_info;

use std::sync::Arc;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};

use crate::commands::*;
use crate::network_monitor::NetworkMonitor;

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

            // Background sampling thread (1000ms tick)
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(1000));
                    let payload = monitor_bg.tick();
                    let _ = app_handle.emit("network-update", &payload);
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
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "reset" => {
                        let monitor = app.state::<Arc<NetworkMonitor>>();
                        monitor.reset_session();
                    }
                    "update" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                            let _ = window.emit("check-for-updates", ());
                        }
                    }
                    "github" => {
                        let _ = open_external_url("https://github.com/Acid-hastam/KojaRaft".to_string());
                    }
                    "quit" => {
                        app.exit(0);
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
                            if window.is_visible().unwrap_or(false) {
                                let _ = window.hide();
                            } else {
                                let _ = window.show();
                                let _ = window.set_focus();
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running KojaRaft application");
}
