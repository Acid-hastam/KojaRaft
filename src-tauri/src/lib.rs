pub mod commands;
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
    let monitor = NetworkMonitor::new();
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
            let separator = MenuItem::with_id(app, "sep", "---", false, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            let tray_menu = Menu::with_items(app, &[&show_item, &reset_item, &separator, &quit_item])?;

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
        ])
        .run(tauri::generate_context!())
        .expect("error while running KojaRaft application");
}
