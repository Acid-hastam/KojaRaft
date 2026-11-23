use std::sync::Arc;
use tauri::{AppHandle, State, Window};
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;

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
    Ok(monitor.tick())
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
