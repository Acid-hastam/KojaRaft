use std::sync::Arc;
use tauri::{AppHandle, State, Window};
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;

use crate::mikrotik_client::{
    AppAutoSyncRule, LanDeviceStats, MikroTikClient, MikroTikConfig, MikroTikStatus,
};
use crate::network_monitor::{NetworkMonitor, NetworkUpdatePayload};

#[tauri::command]
pub fn reset_session_stats(monitor: State<'_, Arc<NetworkMonitor>>) -> Result<String, String> {
    monitor.reset_session();
    Ok("Session counters reset successfully".to_string())
}

#[tauri::command]
pub fn get_latest_network_stats(
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<NetworkUpdatePayload, String> {
    Ok(monitor.get_latest_payload())
}

#[tauri::command]
pub fn is_admin_mode(monitor: State<'_, Arc<NetworkMonitor>>) -> bool {
    monitor.is_elevated()
}

#[tauri::command]
pub fn minimize_window(window: Window) -> Result<(), String> {
    window.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn toggle_maximize_window(window: Window) -> Result<(), String> {
    if window.is_maximized().unwrap_or(false) {
        window.unmaximize().map_err(|e| e.to_string())
    } else {
        window.maximize().map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn close_window(window: Window) -> Result<(), String> {
    window.close().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hide_to_tray(window: Window) -> Result<(), String> {
    window.hide().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn show_window(window: Window) -> Result<(), String> {
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())
}

/// Open an external URL in the default web browser via Windows ShellExecute
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let wide_url: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let verb: Vec<u16> = "open\0".encode_utf16().collect();

    unsafe {
        let res = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(wide_url.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOW,
        );

        if res.0 as usize > 32 {
            Ok(())
        } else {
            Err(format!("Failed to open URL with code {:?}", res.0))
        }
    }
}

/// Restart the application with Administrator privileges via ShellExecute "runas"
#[tauri::command]
pub fn restart_as_admin(app: AppHandle) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let wide_exe: Vec<u16> = current_exe
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();

    unsafe {
        let res = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(wide_exe.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOW,
        );

        if res.0 as usize > 32 {
            app.exit(0);
            Ok(())
        } else {
            Err(format!("UAC Elevation cancelled or failed with code {:?}", res.0))
        }
    }
}

#[tauri::command]
pub fn get_mikrotik_config(
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<MikroTikConfig, String> {
    Ok(monitor.mikrotik().get_config())
}

#[tauri::command]
pub fn save_mikrotik_config(
    config: MikroTikConfig,
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<(), String> {
    monitor.mikrotik().set_config(config)
}

#[tauri::command]
pub fn test_mikrotik_connection(
    config: MikroTikConfig,
) -> Result<MikroTikStatus, String> {
    let client = match MikroTikClient::new(config) {
        Ok(c) => c,
        Err(e) => {
            return Ok(MikroTikStatus {
                connected: false,
                identity: None,
                version: None,
                board_name: None,
                interfaces: vec![],
                error: Some(e),
            });
        }
    };

    match client.test_connection() {
        Ok(info) => Ok(MikroTikStatus {
            connected: true,
            identity: Some(info.identity),
            version: Some(info.version),
            board_name: Some(info.board_name),
            interfaces: info.interfaces,
            error: None,
        }),
        Err(e) => Ok(MikroTikStatus {
            connected: false,
            identity: None,
            version: None,
            board_name: None,
            interfaces: vec![],
            error: Some(e),
        }),
    }
}

#[tauri::command]
pub fn get_mikrotik_interfaces(
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<Vec<String>, String> {
    let cfg = monitor.mikrotik().get_config();
    let client = MikroTikClient::new(cfg)?;
    client.get_interfaces()
}

#[tauri::command]
pub fn add_ip_to_mikrotik_list(
    list_name: String,
    ip: String,
    comment: String,
    timeout: Option<String>,
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<(), String> {
    let cfg = monitor.mikrotik().get_config();
    if !cfg.enabled {
        return Err("MikroTik RouterOS integration is disabled in settings".to_string());
    }
    let client = MikroTikClient::new(cfg)?;
    client.add_to_address_list(&list_name, &ip, &comment, timeout.as_deref())
}

#[tauri::command]
pub fn remove_ip_from_mikrotik_list(
    list_name: Option<String>,
    ip: String,
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<usize, String> {
    let cfg = monitor.mikrotik().get_config();
    if !cfg.enabled {
        return Err("MikroTik RouterOS integration is disabled in settings".to_string());
    }
    let client = MikroTikClient::new(cfg)?;
    let removed = client.remove_from_address_list(list_name.as_deref(), &ip)?;
    if removed > 0 {
        monitor.mikrotik().forget_synced_ip(&ip);
    }
    Ok(removed)
}

#[tauri::command]
pub fn cleanup_app_mikrotik_entries(
    app_name: String,
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<usize, String> {
    let cfg = monitor.mikrotik().get_config();
    if !cfg.enabled {
        return Err("MikroTik RouterOS integration is disabled in settings".to_string());
    }
    let client = MikroTikClient::new(cfg)?;
    let deleted = client.cleanup_app_entries(&app_name, None)?;
    monitor.mikrotik().forget_synced_app(&app_name);
    Ok(deleted)
}

#[tauri::command]
pub fn set_app_auto_sync_rule(
    app_name: String,
    rule: AppAutoSyncRule,
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<(), String> {
    monitor.mikrotik().set_app_rule(app_name, rule)
}

#[tauri::command]
pub fn get_app_auto_sync_rules(
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<std::collections::HashMap<String, AppAutoSyncRule>, String> {
    Ok(monitor.mikrotik().get_app_rules())
}

#[tauri::command]
pub fn get_mikrotik_lan_devices(
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<Vec<LanDeviceStats>, String> {
    let cfg = monitor.mikrotik().get_config();
    if !cfg.enabled {
        return Err("MikroTik RouterOS integration is disabled in settings".to_string());
    }
    let client = MikroTikClient::new(cfg)?;
    client.get_lan_devices()
}
