use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::*;
use windows::Win32::Security::*;
use windows::Win32::System::Threading::*;

use crate::process_info::get_process_metadata;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RouteType {
    VPN,
    DIRECT,
    HYBRID,
    IDLE,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SocketEndpointSummary {
    pub local: String,
    pub remote: String,
    pub protocol: String,
    pub is_vpn: bool,
    pub state: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProcessNetworkStats {
    pub pid: u32,
    pub name: String,
    pub exe_path: String,
    pub icon_base64: Option<String>,
    pub memory_bytes: u64,
    pub download_speed: u64, // bytes/sec
    pub upload_speed: u64,   // bytes/sec
    pub session_download: u64, // bytes
    pub session_upload: u64,   // bytes
    pub route_type: RouteType,
    pub active_sockets: u32,
    pub is_system_noise: bool,
    pub top_endpoints: Vec<SocketEndpointSummary>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NetworkUpdatePayload {
    pub timestamp: u64,
    pub global_download_speed: u64, // bytes/sec
    pub global_upload_speed: u64,   // bytes/sec
    pub global_session_download: u64,
    pub global_session_upload: u64,
    pub is_elevated: bool,
    pub active_connections_count: usize,
    pub active_processes_count: usize,
    pub processes: Vec<ProcessNetworkStats>,
}

#[derive(Default)]
struct ProcessSessionData {
    session_download: u64,
    session_upload: u64,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct SocketKey {
    local_ip: u32,
    local_port: u16,
    remote_ip: u32,
    remote_port: u16,
}

pub struct NetworkMonitor {
    is_elevated: bool,
    session_data: Mutex<HashMap<u32, ProcessSessionData>>,
    persisted_processes: Mutex<HashMap<String, ProcessNetworkStats>>,
    global_session_download: Mutex<u64>,
    global_session_upload: Mutex<u64>,
    last_socket_bytes: Mutex<HashMap<SocketKey, (u64, u64)>>,
    last_if_octets: Mutex<Option<(u64, u64)>>,
    reset_requested: AtomicBool,
}

impl NetworkMonitor {
    pub fn new() -> Arc<Self> {
        let is_elevated = check_is_elevated();
        Arc::new(Self {
            is_elevated,
            session_data: Mutex::new(HashMap::new()),
            persisted_processes: Mutex::new(HashMap::new()),
            global_session_download: Mutex::new(0),
            global_session_upload: Mutex::new(0),
            last_socket_bytes: Mutex::new(HashMap::new()),
            last_if_octets: Mutex::new(None),
            reset_requested: AtomicBool::new(false),
        })
    }

    pub fn reset_session(&self) {
        self.reset_requested.store(true, Ordering::SeqCst);
    }

    pub fn is_elevated(&self) -> bool {
        self.is_elevated
    }

    /// Perform a 1-second sampling tick and return the complete payload
    pub fn tick(&self) -> NetworkUpdatePayload {
        if self.reset_requested.swap(false, Ordering::SeqCst) {
            self.session_data.lock().clear();
            self.persisted_processes.lock().clear();
            *self.global_session_download.lock() = 0;
            *self.global_session_upload.lock() = 0;
            self.last_socket_bytes.lock().clear();
        }

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // 1. Get global interface throughput delta
        let (if_down_delta, if_up_delta) = self.get_interface_deltas();

        // 2. Scan active sockets (TCP & UDP)
        let active_tcp = self.get_active_tcp_connections();
        let active_udp = self.get_active_udp_listeners();

        // 3. Collect socket endpoints and route info grouped by PID
        let mut pid_sockets: HashMap<u32, Vec<SocketEndpointSummary>> = HashMap::new();
        let mut pid_vpn_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_direct_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_estats_bytes: HashMap<u32, (u64, u64)> = HashMap::new();

        let mut current_socket_bytes = HashMap::new();
        let mut total_estats_in = 0u64;
        let mut total_estats_out = 0u64;

        let (is_vpn_running, is_wiresock_running) = check_is_system_vpn_running();
        let wiresock_rules = get_wiresock_rules(is_wiresock_running);

        for (pid, tcp_row, local_ip, local_port, remote_ip, remote_port, is_estab) in &active_tcp {
            // Filter out listening or wildcard sockets (0.0.0.0:0)
            if remote_ip.is_unspecified() || *remote_port == 0 {
                continue;
            }

            let meta = get_process_metadata(*pid);
            let is_disallowed = is_app_matched(&meta.name, &wiresock_rules.disallowed_apps);
            let is_vpn = if is_disallowed {
                false
            } else {
                is_vpn_or_proxy_endpoint(
                    *remote_ip,
                    *remote_port,
                    &meta.name,
                    is_vpn_running,
                    &wiresock_rules,
                )
            };

            if is_vpn {
                *pid_vpn_count.entry(*pid).or_insert(0) += 1;
            } else if !remote_ip.is_unspecified() && !remote_ip.is_loopback() {
                *pid_direct_count.entry(*pid).or_insert(0) += 1;
            }

            let state_str = if *is_estab { "ESTABLISHED" } else { "ACTIVE" };
            let summary = SocketEndpointSummary {
                local: format!("{}:{}", local_ip, local_port),
                remote: format!("{}:{}", remote_ip, remote_port),
                protocol: "TCP".to_string(),
                is_vpn,
                state: state_str.to_string(),
            };
            pid_sockets.entry(*pid).or_default().push(summary);

            // If established, attempt EStats retrieval
            if *is_estab {
                let key = SocketKey {
                    local_ip: u32::from_be_bytes(local_ip.octets()),
                    local_port: *local_port,
                    remote_ip: u32::from_be_bytes(remote_ip.octets()),
                    remote_port: *remote_port,
                };

                if let Some((bytes_in, bytes_out)) = self.poll_tcp_estats(tcp_row) {
                    current_socket_bytes.insert(key.clone(), (bytes_in, bytes_out));

                    let last_map = self.last_socket_bytes.lock();
                    if let Some(&(last_in, last_out)) = last_map.get(&key) {
                        let delta_in = bytes_in.saturating_sub(last_in);
                        let delta_out = bytes_out.saturating_sub(last_out);
                        if delta_in > 0 || delta_out > 0 {
                            let entry = pid_estats_bytes.entry(*pid).or_insert((0, 0));
                            entry.0 += delta_in;
                            entry.1 += delta_out;
                            total_estats_in += delta_in;
                            total_estats_out += delta_out;
                        }
                    }
                }
            }
        }

        *self.last_socket_bytes.lock() = current_socket_bytes;

        let total_connections = active_tcp.len() + active_udp.len();

        // 4. Distribute bandwidth & calculate speeds
        // If EStats captured bytes, use them; otherwise distribute interface delta across active sockets
        let use_estats = total_estats_in > 0 || total_estats_out > 0;
        let global_down_speed = if use_estats {
            total_estats_in.max(if_down_delta)
        } else {
            if_down_delta
        };
        let global_up_speed = if use_estats {
            total_estats_out.max(if_up_delta)
        } else {
            if_up_delta
        };

        // Update global session counters
        {
            let mut g_down = self.global_session_download.lock();
            let mut g_up = self.global_session_upload.lock();
            *g_down += global_down_speed;
            *g_up += global_up_speed;
        }

        let mut session_map = self.session_data.lock();

        // Calculate active PID weights
        let total_active_sockets: u32 = pid_sockets.values().map(|v| v.len() as u32).sum();

        let mut grouped: HashMap<String, ProcessNetworkStats> = HashMap::new();

        for (&pid, sockets) in &pid_sockets {
            let meta = get_process_metadata(pid);
            let is_disallowed = is_app_matched(&meta.name, &wiresock_rules.disallowed_apps);

            let vpn_c = *pid_vpn_count.get(&pid).unwrap_or(&0);
            let dir_c = *pid_direct_count.get(&pid).unwrap_or(&0);

            let route_type = if is_disallowed {
                RouteType::DIRECT
            } else if vpn_c > 0 && dir_c > 0 {
                RouteType::HYBRID
            } else if vpn_c > 0 {
                RouteType::VPN
            } else if dir_c > 0 {
                RouteType::DIRECT
            } else {
                RouteType::IDLE
            };

            // Speeds for this process
            let (down_spd, up_spd) = if use_estats {
                let (e_in, e_out) = pid_estats_bytes.get(&pid).copied().unwrap_or((0, 0));
                (e_in, e_out)
            } else if total_active_sockets > 0 {
                let weight = sockets.len() as f64 / total_active_sockets as f64;
                let d = (global_down_speed as f64 * weight).round() as u64;
                let u = (global_up_speed as f64 * weight).round() as u64;
                (d, u)
            } else {
                (0, 0)
            };

            let session = session_map.entry(pid).or_default();
            session.session_download += down_spd;
            session.session_upload += up_spd;

            let is_noise = is_system_noise_process(&meta.name);
            let top_endpoints: Vec<SocketEndpointSummary> = sockets.iter().take(4).cloned().collect();

            let group_key = meta.name.to_lowercase();
            if let Some(existing) = grouped.get_mut(&group_key) {
                existing.download_speed += down_spd;
                existing.upload_speed += up_spd;
                existing.session_download += session.session_download;
                existing.session_upload += session.session_upload;
                existing.memory_bytes += meta.memory_bytes;
                existing.active_sockets += sockets.len() as u32;
                if is_disallowed {
                    existing.route_type = RouteType::DIRECT;
                } else if existing.route_type != route_type {
                    if (existing.route_type == RouteType::VPN && route_type == RouteType::DIRECT)
                        || (existing.route_type == RouteType::DIRECT && route_type == RouteType::VPN)
                    {
                        existing.route_type = RouteType::HYBRID;
                    } else if existing.route_type == RouteType::IDLE {
                        existing.route_type = route_type;
                    }
                }
                for ep in top_endpoints {
                    if existing.top_endpoints.len() < 6 {
                        existing.top_endpoints.push(ep);
                    }
                }
            } else {
                grouped.insert(
                    group_key,
                    ProcessNetworkStats {
                        pid,
                        name: meta.name,
                        exe_path: meta.exe_path,
                        icon_base64: meta.icon_base64,
                        memory_bytes: meta.memory_bytes,
                        download_speed: down_spd,
                        upload_speed: up_spd,
                        session_download: session.session_download,
                        session_upload: session.session_upload,
                        route_type,
                        active_sockets: sockets.len() as u32,
                        is_system_noise: is_noise,
                        top_endpoints,
                    },
                );
            }
        }

        let mut persisted = self.persisted_processes.lock();

        // 1. Update persisted cache with currently active processes
        for (key, stats) in &grouped {
            if let Some(existing) = persisted.get_mut(key) {
                existing.pid = stats.pid;
                existing.download_speed = stats.download_speed;
                existing.upload_speed = stats.upload_speed;
                existing.session_download = stats.session_download;
                existing.session_upload = stats.session_upload;
                existing.memory_bytes = stats.memory_bytes;
                existing.active_sockets = stats.active_sockets;
                existing.route_type = stats.route_type;
                if !stats.top_endpoints.is_empty() {
                    existing.top_endpoints = stats.top_endpoints.clone();
                }
            } else {
                persisted.insert(key.clone(), stats.clone());
            }
        }

        // 2. For previously seen processes not active in this tick, set instantaneous speed to 0 and active_sockets to 0, but KEEP session data and endpoints!
        for (key, stats) in persisted.iter_mut() {
            if !grouped.contains_key(key) {
                stats.download_speed = 0;
                stats.upload_speed = 0;
                stats.active_sockets = 0;
            }
        }

        // 3. Return all tracked processes that have either current speed > 0 or session data > 0
        let mut processes_stats: Vec<ProcessNetworkStats> = persisted
            .values()
            .filter(|p| p.download_speed + p.upload_speed > 0 || p.session_download + p.session_upload > 0)
            .cloned()
            .collect();

        // Sort processes: by download speed desc, then upload speed desc, then session total desc
        processes_stats.sort_by(|a, b| {
            let a_active = a.download_speed + a.upload_speed;
            let b_active = b.download_speed + b.upload_speed;
            b_active
                .cmp(&a_active)
                .then_with(|| (b.session_download + b.session_upload).cmp(&(a.session_download + a.session_upload)))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let g_down_session = *self.global_session_download.lock();
        let g_up_session = *self.global_session_upload.lock();

        NetworkUpdatePayload {
            timestamp,
            global_download_speed: global_down_speed,
            global_upload_speed: global_up_speed,
            global_session_download: g_down_session,
            global_session_upload: g_up_session,
            is_elevated: self.is_elevated,
            active_connections_count: total_connections,
            active_processes_count: processes_stats.len(),
            processes: processes_stats,
        }
    }

    /// Read interface throughput delta from the primary physical network adapter
    fn get_interface_deltas(&self) -> (u64, u64) {
        unsafe {
            let mut best_index: u32 = 0;
            // Best route to internet (8.8.8.8)
            let dest_ip = u32::from_be_bytes([8, 8, 8, 8]);
            let _ = GetBestInterface(dest_ip, &mut best_index);

            let mut size: u32 = 0;
            let _ = GetIfTable(None, &mut size, false);
            if size == 0 {
                return (0, 0);
            }

            let mut buffer: Vec<u8> = vec![0; size as usize];
            let ret = GetIfTable(Some(buffer.as_mut_ptr() as *mut MIB_IFTABLE), &mut size, false);
            if ret != 0 {
                return (0, 0);
            }

            let table = &*(buffer.as_ptr() as *const MIB_IFTABLE);
            let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);

            let mut total_in: u64 = 0;
            let mut total_out: u64 = 0;
            let mut found = false;

            if best_index > 0 {
                for row in rows {
                    if row.dwIndex == best_index {
                        total_in = row.dwInOctets as u64;
                        total_out = row.dwOutOctets as u64;
                        found = true;
                        break;
                    }
                }
            }

            if !found {
                for row in rows {
                    let desc_len = (row.dwDescrLen as usize).min(row.bDescr.len());
                    let desc_str = String::from_utf8_lossy(&row.bDescr[..desc_len]).to_lowercase();
                    if desc_str.contains("hyper-v") || desc_str.contains("wsl") || desc_str.contains("virtual") || desc_str.contains("loopback") {
                        continue;
                    }
                    if (row.dwType == 6 || row.dwType == 71) && (row.dwInOctets > 0 || row.dwOutOctets > 0) {
                        if (row.dwInOctets as u64) > total_in {
                            total_in = row.dwInOctets as u64;
                            total_out = row.dwOutOctets as u64;
                        }
                    }
                }
            }

            let mut last_opt = self.last_if_octets.lock();
            let deltas = if let Some((prev_in, prev_out)) = *last_opt {
                let d_in = if total_in >= prev_in {
                    total_in - prev_in
                } else {
                    0
                };
                let d_out = if total_out >= prev_out {
                    total_out - prev_out
                } else {
                    0
                };
                (d_in, d_out)
            } else {
                (0, 0)
            };

            *last_opt = Some((total_in, total_out));
            deltas
        }
    }

    /// Retrieve active IPv4 TCP sockets (excluding listening sockets and 0.0.0.0)
    fn get_active_tcp_connections(&self) -> Vec<(u32, MIB_TCPROW_LH, Ipv4Addr, u16, Ipv4Addr, u16, bool)> {
        let mut results = Vec::new();
        unsafe {
            let mut size: u32 = 0;
            let _ = GetExtendedTcpTable(
                None,
                &mut size,
                false,
                AF_INET.0 as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );

            if size == 0 {
                return results;
            }

            let mut buffer: Vec<u8> = vec![0; size as usize];
            let ret = GetExtendedTcpTable(
                Some(buffer.as_mut_ptr() as *mut c_void),
                &mut size,
                false,
                AF_INET.0 as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );

            if ret != NO_ERROR.0 {
                return results;
            }

            let table = &*(buffer.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
            let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);

            for row in rows {
                let pid = row.dwOwningPid;
                if pid == 0 || row.dwRemoteAddr == 0 || row.dwState == 2 {
                    continue;
                }

                let local_ip = Ipv4Addr::from(u32::from_be(row.dwLocalAddr));
                let local_port = u16::from_be(row.dwLocalPort as u16);
                let remote_ip = Ipv4Addr::from(u32::from_be(row.dwRemoteAddr));
                let remote_port = u16::from_be(row.dwRemotePort as u16);

                if remote_ip.is_unspecified() || remote_port == 0 {
                    continue;
                }

                let is_estab = row.dwState == 5; // MIB_TCP_STATE_ESTAB

                let mut tcp_row: MIB_TCPROW_LH = std::mem::zeroed();
                tcp_row.Anonymous.dwState = row.dwState;
                tcp_row.dwLocalAddr = row.dwLocalAddr;
                tcp_row.dwLocalPort = row.dwLocalPort;
                tcp_row.dwRemoteAddr = row.dwRemoteAddr;
                tcp_row.dwRemotePort = row.dwRemotePort;

                results.push((pid, tcp_row, local_ip, local_port, remote_ip, remote_port, is_estab));
            }
        }
        results
    }

    /// Retrieve active IPv4 UDP listening sockets
    fn get_active_udp_listeners(&self) -> Vec<(u32, Ipv4Addr, u16)> {
        let mut results = Vec::new();
        unsafe {
            let mut size: u32 = 0;
            let _ = GetExtendedUdpTable(
                None,
                &mut size,
                false,
                AF_INET.0 as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );

            if size == 0 {
                return results;
            }

            let mut buffer: Vec<u8> = vec![0; size as usize];
            let ret = GetExtendedUdpTable(
                Some(buffer.as_mut_ptr() as *mut c_void),
                &mut size,
                false,
                AF_INET.0 as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );

            if ret != NO_ERROR.0 {
                return results;
            }

            let table = &*(buffer.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
            let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);

            for row in rows {
                let pid = row.dwOwningPid;
                if pid == 0 {
                    continue;
                }
                let local_ip = Ipv4Addr::from(u32::from_be(row.dwLocalAddr));
                let local_port = u16::from_be(row.dwLocalPort as u16);
                results.push((pid, local_ip, local_port));
            }
        }
        results
    }

    /// Try to read TCP EStats for an established TCP connection
    fn poll_tcp_estats(&self, tcp_row: &MIB_TCPROW_LH) -> Option<(u64, u64)> {
        unsafe {
            let rw = TCP_ESTATS_DATA_RW_v0 {
                EnableCollection: true.into(),
            };
            let rw_slice = std::slice::from_raw_parts(
                &rw as *const _ as *const u8,
                std::mem::size_of::<TCP_ESTATS_DATA_RW_v0>(),
            );

            // Attempt to enable EStats data collection
            let set_res = SetPerTcpConnectionEStats(
                tcp_row,
                TcpConnectionEstatsData,
                rw_slice,
                0,
                0,
            );

            if set_res != NO_ERROR.0 {
                return None;
            }

            let mut rod = std::mem::zeroed::<TCP_ESTATS_DATA_ROD_v0>();
            let rod_slice = std::slice::from_raw_parts_mut(
                &mut rod as *mut _ as *mut u8,
                std::mem::size_of::<TCP_ESTATS_DATA_ROD_v0>(),
            );

            let get_res = GetPerTcpConnectionEStats(
                tcp_row,
                TcpConnectionEstatsData,
                None,
                0,
                None,
                0,
                Some(rod_slice),
                0,
            );

            if get_res == NO_ERROR.0 {
                Some((rod.DataBytesIn, rod.DataBytesOut))
            } else {
                None
            }
        }
    }
}

/// Check if a process is a known Windows OS background service
pub fn is_system_noise_process(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "svchost.exe"
            | "system"
            | "registry"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "dwm.exe"
            | "spoolsv.exe"
            | "searchhost.exe"
            | "sihost.exe"
            | "fontdrvhost.exe"
            | "runtimebroker.exe"
            | "taskhostw.exe"
            | "smartscreen.exe"
            | "wlanext.exe"
            | "securityhealthservice.exe"
            | "conhost.exe"
            | "compattelrunner.exe"
    )
}

/// Check if a known VPN or proxy client is running on the system.
/// Returns (is_any_vpn_running, is_wiresock_running).
pub fn check_is_system_vpn_running() -> (bool, bool) {
    let mut pids = [0u32; 1024];
    let mut bytes_returned = 0u32;
    let mut any_vpn = false;
    let mut wiresock = false;
    unsafe {
        if windows::Win32::System::ProcessStatus::K32EnumProcesses(
            pids.as_mut_ptr(),
            (pids.len() * 4) as u32,
            &mut bytes_returned,
        )
        .as_bool()
        {
            let count = (bytes_returned as usize / 4).min(pids.len());
            for &pid in &pids[..count] {
                if pid <= 4 {
                    continue;
                }
                if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    if !handle.is_invalid() {
                        let mut path_buf = [0u16; 512];
                        let mut path_len = path_buf.len() as u32;
                        if QueryFullProcessImageNameW(
                            handle,
                            PROCESS_NAME_FORMAT(0),
                            windows::core::PWSTR(path_buf.as_mut_ptr()),
                            &mut path_len,
                        )
                        .is_ok()
                        {
                            let path = String::from_utf16_lossy(&path_buf[..path_len as usize])
                                .to_ascii_lowercase();
                            if path.contains("wiresock") {
                                wiresock = true;
                                any_vpn = true;
                            } else if path.contains("v2ray")
                                || path.contains("xray")
                                || path.contains("clash")
                                || path.contains("sing-box")
                                || path.contains("nekoray")
                                || path.contains("nekobox")
                                || path.contains("hiddify")
                                || path.contains("outline")
                                || path.contains("wireguard")
                                || path.contains("openvpn")
                                || path.contains("warp")
                                || path.contains("psiphon")
                            {
                                any_vpn = true;
                            }
                        }
                        let _ = CloseHandle(handle);
                    }
                }
            }
        }
    }
    (any_vpn, wiresock)
}

#[derive(Default, Clone, Debug)]
pub struct WireSockRules {
    pub is_running: bool,
    pub is_connected: bool,
    pub allowed_apps: HashSet<String>,
    pub disallowed_apps: HashSet<String>,
}

fn parse_app_list(s: &str, target: &mut HashSet<String>) {
    for part in s.split(',') {
        let trimmed = part.trim().to_ascii_lowercase();
        if !trimmed.is_empty() {
            target.insert(trimmed.clone());
            if trimmed.ends_with(".exe") {
                target.insert(trimmed[..trimmed.len() - 4].to_string());
            } else {
                target.insert(format!("{}.exe", trimmed));
            }
        }
    }
}

pub fn get_wiresock_rules(wiresock_running: bool) -> WireSockRules {
    let mut rules = WireSockRules::default();
    if !wiresock_running {
        return rules;
    }
    rules.is_running = true;

    let base_path = std::path::Path::new(r"C:\ProgramData\WireSock Foundation\WireSock Secure Connect");
    let xml_path = base_path.join("wiresock.config");

    let mut active_config = String::new();

    if let Ok(content) = std::fs::read_to_string(&xml_path) {
        if content.contains("<ConnectionStatus>3</ConnectionStatus>") {
            rules.is_connected = true;
        } else {
            rules.is_connected = true;
        }

        if let Some(start) = content.find("<ActiveConfig>") {
            if let Some(end) = content[start..].find("</ActiveConfig>") {
                active_config = content[start + "<ActiveConfig>".len()..start + end].trim().to_string();
            }
        }

        if let Some(start) = content.find("<DisallowedApps>") {
            if let Some(end) = content[start..].find("</DisallowedApps>") {
                let text = &content[start + "<DisallowedApps>".len()..start + end];
                parse_app_list(text, &mut rules.disallowed_apps);
            }
        }

        if let Some(start) = content.find("<AllowedApps>") {
            if let Some(end) = content[start..].find("</AllowedApps>") {
                let text = &content[start + "<AllowedApps>".len()..start + end];
                parse_app_list(text, &mut rules.allowed_apps);
            }
        }
    } else {
        rules.is_connected = true;
    }

    let profiles_dir = base_path.join("Profiles");
    let mut profile_files = Vec::new();

    if !active_config.is_empty() {
        let active_file = profiles_dir.join(format!("{}.conf", active_config));
        if active_file.exists() {
            profile_files.push(active_file);
        }
    }

    if profile_files.is_empty() {
        if let Ok(entries) = std::fs::read_dir(&profiles_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().map_or(false, |ext| ext == "conf") {
                    profile_files.push(p);
                }
            }
        }
    }

    for p in profile_files {
        if let Ok(conf_text) = std::fs::read_to_string(&p) {
            for line in conf_text.lines() {
                let trimmed = line.trim();
                if let Some(idx) = trimmed.find("DisallowedApps") {
                    if let Some(eq_idx) = trimmed[idx..].find('=') {
                        let val = &trimmed[idx + eq_idx + 1..];
                        parse_app_list(val, &mut rules.disallowed_apps);
                    }
                } else if let Some(idx) = trimmed.find("AllowedApps") {
                    if let Some(eq_idx) = trimmed[idx..].find('=') {
                        let val = &trimmed[idx + eq_idx + 1..];
                        parse_app_list(val, &mut rules.allowed_apps);
                    }
                }
            }
        }
    }

    rules
}

fn is_app_matched(app_name: &str, set: &HashSet<String>) -> bool {
    let lower = app_name.to_ascii_lowercase();
    if set.contains(&lower) {
        return true;
    }
    if lower.ends_with(".exe") {
        let stem = &lower[..lower.len() - 4];
        if set.contains(stem) {
            return true;
        }
    } else {
        let with_exe = format!("{}.exe", lower);
        if set.contains(&with_exe) {
            return true;
        }
    }
    false
}

/// Check if a destination IP / port is VPN, TUN, or local proxy
pub fn is_vpn_or_proxy_endpoint(
    ip: Ipv4Addr,
    port: u16,
    proc_name: &str,
    vpn_running: bool,
    wiresock_rules: &WireSockRules,
) -> bool {
    // 1. Loopback proxy (v2ray, clash, sing-box, shadowsocks, privoxy, etc.)
    if ip.is_loopback() {
        return true;
    }

    let octets = ip.octets();

    // 2. TUN fake-IP ranges: 198.18.0.0/15 (198.18.0.0 - 198.19.255.255)
    if octets[0] == 198 && (octets[1] == 18 || octets[1] == 19) {
        return true;
    }

    // 3. Virtual adapter private subnets commonly configured by WireGuard/OpenVPN
    if octets[0] == 172 && octets[1] == 19 {
        return true;
    }

    // 4. Tailscale / CGNAT VPN subnet: 100.64.0.0/10
    if octets[0] == 100 && (octets[1] >= 64 && octets[1] <= 127) {
        return true;
    }

    // 5. Private LAN or Gateway proxy ports
    let is_private = ip.is_private();
    if is_private {
        match port {
            1080 | 1081 | 1082 | 10808 | 10809 | 7890 | 7891 | 7892 | 7893 | 9090 | 2080 | 2081 => {
                return true;
            }
            _ => return false,
        }
    }

    if ip.is_unspecified() || ip.is_broadcast() {
        return false;
    }

    let lower_name = proc_name.to_ascii_lowercase();

    // 6. WireSock WFP Split Tunneling
    if wiresock_rules.is_connected {
        // If the app is explicitly disallowed, it BYPASSES the tunnel completely (Direct)!
        if is_app_matched(&lower_name, &wiresock_rules.disallowed_apps) {
            return false;
        }

        // If AllowedApps whitelist exists and this app is not in it, it bypasses the tunnel!
        if !wiresock_rules.allowed_apps.is_empty() && !is_app_matched(&lower_name, &wiresock_rules.allowed_apps) {
            return false;
        }

        // Non-bypassed traffic is routed through WireSock VPN
        return true;
    }

    // 7. Telegram subnets: In restricted environments, Telegram cannot connect directly
    if lower_name.contains("telegram")
        || (octets[0] == 149 && octets[1] == 154)
        || (octets[0] == 91 && octets[1] == 108)
        || (octets[0] == 95 && octets[1] == 161 && octets[2] >= 192 && octets[2] <= 207)
    {
        if vpn_running {
            return true;
        }
    }

    // 8. Other general transparent VPN (Discord, etc.)
    if vpn_running && !is_private {
        if lower_name.contains("discord") || lower_name.contains("twitter") || lower_name.contains("youtube") {
            return true;
        }
    }

    false
}

/// Verify if the running process has Administrator privileges
fn check_is_elevated() -> bool {
    unsafe {
        let mut handle: HANDLE = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle).is_err() {
            return false;
        }

        let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
        let mut return_length: u32 = 0;
        let res = GetTokenInformation(
            handle,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut return_length,
        );

        let _ = CloseHandle(handle);
        res.is_ok() && elevation.TokenIsElevated != 0
    }
}
