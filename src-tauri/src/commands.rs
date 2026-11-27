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
pub async fn close_window(
    window: Window,
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<(), String> {
    // Hide immediately so UI closes instantaneously, then purge cleanup_on_exit MikroTik rules
    let _ = window.hide();
    let mikrotik = monitor.mikrotik();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        mikrotik.cleanup_all_exit_rules();
    })
    .await;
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

/// Open an external HTTP/HTTPS URL in the default web browser via Windows ShellExecute
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Only http:// and https:// URLs are allowed".to_string());
    }

    let wide_url: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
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
    config: Option<MikroTikConfig>,
    monitor: State<'_, Arc<NetworkMonitor>>,
) -> Result<Vec<String>, String> {
    let cfg = config.unwrap_or_else(|| monitor.mikrotik().get_config());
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
    let client = MikroTikClient::new_cleanup(cfg)?;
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
    let client = MikroTikClient::new_cleanup(cfg)?;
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

#[derive(Clone, Debug, serde::Serialize)]
pub struct IpApiLookupPayload {
    pub ip_info: serde_json::Value,
    pub dns_info: Option<serde_json::Value>,
    pub dns_error: Option<String>,
}

fn sanitize_ip_query(raw: Option<String>) -> String {
    let mut s = raw.unwrap_or_default().trim().to_string();
    if let Some(rest) = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
    {
        s = rest.to_string();
    }
    if let Some((host_part, _)) = s.split_once('/') {
        s = host_part.to_string();
    }
    if let Some((host_part, _)) = s.split_once('?') {
        s = host_part.to_string();
    }
    s.trim().to_string()
}

fn generate_edns_subdomain() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let mut state = nanos ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    if state == 0 {
        state = 0xCAFE_BABE_1234_5678;
    }
    const CHARS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = String::with_capacity(32);
    for _ in 0..32 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.push(CHARS[(state as usize) % CHARS.len()] as char);
    }
    out
}

/// Fetch IP geolocation & EDNS resolver telemetry matching https://ip-api.com/
#[tauri::command]
pub async fn fetch_ip_api_info(query: Option<String>) -> Result<IpApiLookupPayload, String> {
    let clean_query = sanitize_ip_query(query);

    tauri::async_runtime::spawn_blocking(move || {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(7))
            .build()
            .map_err(|e| format!("Failed to create HTTP client: {}", e))?;

        let path_query: String = clean_query
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
            .collect();

        let https_url = if path_query.is_empty() {
            "https://demo.ip-api.com/json/?fields=66842623&lang=en".to_string()
        } else {
            format!(
                "https://demo.ip-api.com/json/{}?fields=66842623&lang=en",
                path_query
            )
        };
        let http_fallback_url = if path_query.is_empty() {
            "http://ip-api.com/json/?fields=66842623&lang=en".to_string()
        } else {
            format!(
                "http://ip-api.com/json/{}?fields=66842623&lang=en",
                path_query
            )
        };

        let fetch_ip = || -> Result<serde_json::Value, String> {
            let resp = client
                .get(&https_url)
                .header("Referer", "https://ip-api.com/")
                .header("Origin", "https://ip-api.com")
                .send();

            let ok_resp = match resp {
                Ok(r) if r.status().is_success() => r,
                _ => client
                    .get(&http_fallback_url)
                    .send()
                    .map_err(|e| format!("IP lookup failed: {}", e))?,
            };

            if !ok_resp.status().is_success() {
                return Err(format!("IP-API returned HTTP {}", ok_resp.status()));
            }

            ok_resp
                .json::<serde_json::Value>()
                .map_err(|e| format!("Failed to parse IP-API response: {}", e))
        };

        let fetch_edns = || -> Result<Option<serde_json::Value>, String> {
            if !path_query.is_empty() {
                return Ok(None);
            }
            let sub = generate_edns_subdomain();
            let edns_url = format!("https://{}.edns.ip-api.com/json?lang=en", sub);
            let resp = client
                .get(&edns_url)
                .header("Referer", "https://ip-api.com/")
                .send()
                .map_err(|e| format!("DNS lookup failed: {}", e))?;
            if !resp.status().is_success() {
                return Err(format!("EDNS returned HTTP {}", resp.status()));
            }
            let val = resp
                .json::<serde_json::Value>()
                .map_err(|e| format!("Failed to parse EDNS JSON: {}", e))?;
            Ok(Some(val))
        };

        let (ip_res, dns_res) = std::thread::scope(|s| {
            let h1 = s.spawn(fetch_ip);
            let h2 = s.spawn(fetch_edns);
            (
                h1.join().unwrap_or_else(|_| Err("IP lookup thread panicked".to_string())),
                h2.join().unwrap_or_else(|_| Err("DNS lookup thread panicked".to_string())),
            )
        });

        let ip_info = ip_res?;
        let (dns_info, dns_error) = match dns_res {
            Ok(v) => (v, None),
            Err(e) => (None, Some(e)),
        };

        Ok(IpApiLookupPayload {
            ip_info,
            dns_info,
            dns_error,
        })
    })
    .await
    .map_err(|e| format!("Lookup task error: {}", e))?
}
