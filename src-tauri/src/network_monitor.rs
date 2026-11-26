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

use crate::process_info::{get_process_metadata, ProcessMetadata};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[allow(non_camel_case_types)]
pub enum RouteType {
    VPN,
    DIRECT,
    HYBRID,
    IDLE,
    MT_VPN,
    MT_DIR,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SocketEndpointSummary {
    pub local: String,
    pub remote: String,
    pub protocol: String,
    pub is_vpn: bool,
    pub state: String,
    pub download_speed: u64, // bytes/sec
    pub upload_speed: u64,   // bytes/sec
    pub total_bytes: u64,    // cumulative bytes
    #[serde(default)]
    pub is_estimated: bool,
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
    pub router_stats: Option<crate::mikrotik_client::RouterStats>,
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
    socket_cumulative_bytes: Mutex<HashMap<SocketKey, u64>>,
    tracked_active_apps: Mutex<HashSet<String>>,
    absent_app_ticks: Mutex<HashMap<String, u8>>,
    last_if_octets: Mutex<Option<(u64, u64)>>,
    last_payload: Mutex<Option<NetworkUpdatePayload>>,
    reset_requested: AtomicBool,
    mikrotik: Arc<crate::mikrotik_client::MikroTikManager>,
}

impl NetworkMonitor {
    pub fn new(mikrotik: Arc<crate::mikrotik_client::MikroTikManager>) -> Arc<Self> {
        let is_elevated = check_is_elevated();
        Arc::new(Self {
            is_elevated,
            session_data: Mutex::new(HashMap::new()),
            persisted_processes: Mutex::new(HashMap::new()),
            global_session_download: Mutex::new(0),
            global_session_upload: Mutex::new(0),
            last_socket_bytes: Mutex::new(HashMap::new()),
            socket_cumulative_bytes: Mutex::new(HashMap::new()),
            tracked_active_apps: Mutex::new(HashSet::new()),
            absent_app_ticks: Mutex::new(HashMap::new()),
            last_if_octets: Mutex::new(None),
            last_payload: Mutex::new(None),
            reset_requested: AtomicBool::new(false),
            mikrotik,
        })
    }

    pub fn mikrotik(&self) -> Arc<crate::mikrotik_client::MikroTikManager> {
        Arc::clone(&self.mikrotik)
    }

    pub fn reset_session(&self) {
        self.reset_requested.store(true, Ordering::SeqCst);
    }

    pub fn is_elevated(&self) -> bool {
        self.is_elevated
    }

    /// Return the most recently sampled payload without triggering an extra tick
    /// (prevents concurrent calls from stealing 1-second EStats/interface deltas).
    pub fn get_latest_payload(&self) -> NetworkUpdatePayload {
        if let Some(cached) = self.last_payload.lock().clone() {
            return cached;
        }
        self.tick()
    }

    /// Perform a 1-second sampling tick and return the complete payload
    pub fn tick(&self) -> NetworkUpdatePayload {
        if self.reset_requested.swap(false, Ordering::SeqCst) {
            self.session_data.lock().clear();
            self.persisted_processes.lock().clear();
            *self.global_session_download.lock() = 0;
            *self.global_session_upload.lock() = 0;
            self.last_socket_bytes.lock().clear();
            self.socket_cumulative_bytes.lock().clear();
            self.tracked_active_apps.lock().clear();
            self.absent_app_ticks.lock().clear();
        }

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // 1. Get global interface throughput delta
        let (if_down_delta, if_up_delta) = self.get_interface_deltas();

        // 2. Scan active sockets (TCP & UDP) and running OS processes in one pass
        let active_tcp = self.get_active_tcp_connections();
        let active_udp = self.get_active_udp_listeners();
        let (is_vpn_running, is_wiresock_running, running_app_names) = scan_running_processes();
        let wiresock_rules = get_wiresock_rules(is_wiresock_running);

        // 3. Collect socket endpoints and route info grouped by PID
        let mut pid_meta_cache: HashMap<u32, ProcessMetadata> = HashMap::new();
        let mut pid_sockets: HashMap<u32, Vec<(SocketKey, SocketEndpointSummary)>> = HashMap::new();
        let mut pid_vpn_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_direct_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_mt_vpn_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_mt_dir_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_estats_bytes: HashMap<u32, (u64, u64)> = HashMap::new();

        let mut current_socket_bytes = HashMap::new();
        let mut total_estats_in = 0u64;
        let mut total_estats_out = 0u64;

        // Snapshot previous socket counters and cumulative map once per tick
        let prev_socket_bytes = self.last_socket_bytes.lock().clone();
        let mut cum_map = self.socket_cumulative_bytes.lock();

        for (pid, tcp_row, local_ip, local_port, remote_ip, remote_port, is_estab) in &active_tcp {
            // Filter out listening or wildcard sockets (0.0.0.0:0)
            if remote_ip.is_unspecified() || *remote_port == 0 {
                continue;
            }

            let meta = pid_meta_cache
                .entry(*pid)
                .or_insert_with(|| get_process_metadata(*pid))
                .clone();
            let is_disallowed = is_app_matched(&meta.name, &wiresock_rules.disallowed_apps);

            // Auto-sync non-loopback, non-private remote IPs to MikroTik if rule enabled
            self.mikrotik.handle_socket_seen(&meta.name, *remote_ip);

            let mt_route = self.mikrotik.check_route(*remote_ip);
            let is_vpn = if let Some(mt) = mt_route {
                mt == RouteType::MT_VPN
            } else if is_disallowed {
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

            if let Some(mt) = mt_route {
                if mt == RouteType::MT_VPN {
                    *pid_mt_vpn_count.entry(*pid).or_insert(0) += 1;
                } else if mt == RouteType::MT_DIR {
                    *pid_mt_dir_count.entry(*pid).or_insert(0) += 1;
                }
            } else if is_vpn {
                *pid_vpn_count.entry(*pid).or_insert(0) += 1;
            } else if !remote_ip.is_unspecified() && !remote_ip.is_loopback() {
                *pid_direct_count.entry(*pid).or_insert(0) += 1;
            }

            let key = SocketKey {
                local_ip: u32::from_be_bytes(local_ip.octets()),
                local_port: *local_port,
                remote_ip: u32::from_be_bytes(remote_ip.octets()),
                remote_port: *remote_port,
            };

            let mut socket_down = 0u64;
            let mut socket_up = 0u64;
            let mut socket_tot = *cum_map.get(&key).unwrap_or(&0);
            let mut socket_estats_ok = false;

            // If established, attempt EStats retrieval
            if *is_estab {
                if let Some((bytes_in, bytes_out)) = self.poll_tcp_estats(tcp_row) {
                    socket_estats_ok = true;
                    current_socket_bytes.insert(key.clone(), (bytes_in, bytes_out));

                    if let Some(&(last_in, last_out)) = prev_socket_bytes.get(&key) {
                        let delta_in = bytes_in.saturating_sub(last_in);
                        let delta_out = bytes_out.saturating_sub(last_out);
                        // Sanity guard against kernel counter wrap/sentinel (> 50 GB/s in 1s)
                        if (delta_in > 0 || delta_out > 0) && delta_in < 50_000_000_000 && delta_out < 50_000_000_000 {
                            let entry = pid_estats_bytes.entry(*pid).or_insert((0, 0));
                            entry.0 = entry.0.saturating_add(delta_in);
                            entry.1 = entry.1.saturating_add(delta_out);
                            total_estats_in = total_estats_in.saturating_add(delta_in);
                            total_estats_out = total_estats_out.saturating_add(delta_out);

                            socket_down = delta_in;
                            socket_up = delta_out;
                        }
                    }

                    let cum = cum_map.entry(key.clone()).or_insert(0);
                    *cum = cum.saturating_add(socket_down.saturating_add(socket_up));
                    // Also seed cumulative with initial EStats bytes if cumulative was 0 and bytes > 0
                    if *cum == 0 && (bytes_in > 0 || bytes_out > 0) && bytes_in < 50_000_000_000_000 && bytes_out < 50_000_000_000_000 {
                        *cum = bytes_in.saturating_add(bytes_out);
                    }
                    socket_tot = *cum;
                }
            }

            let state_str = if *is_estab { "ESTABLISHED" } else { "ACTIVE" };
            let summary = SocketEndpointSummary {
                local: format!("{}:{}", local_ip, local_port),
                remote: format!("{}:{}", remote_ip, remote_port),
                protocol: "TCP".to_string(),
                is_vpn,
                state: state_str.to_string(),
                download_speed: socket_down,
                upload_speed: socket_up,
                total_bytes: socket_tot,
                is_estimated: !socket_estats_ok,
            };
            pid_sockets.entry(*pid).or_default().push((key, summary));
        }

        drop(cum_map);
        *self.last_socket_bytes.lock() = current_socket_bytes;

        // On-App-Exit Auto Cleanup:
        // Check active socket apps + running OS process names with a 5-second grace period
        let apps_with_sockets: HashSet<String> = pid_sockets
            .keys()
            .filter_map(|pid| pid_meta_cache.get(pid).map(|m| m.name.to_ascii_lowercase()))
            .collect();

        {
            let mut tracked = self.tracked_active_apps.lock();
            let mut absent_ticks = self.absent_app_ticks.lock();

            for app in &apps_with_sockets {
                tracked.insert(app.clone());
                absent_ticks.remove(app);
            }

            let tracked_snapshot: Vec<String> = tracked.iter().cloned().collect();
            for app in tracked_snapshot {
                if apps_with_sockets.contains(&app) {
                    continue;
                }

                // If the process is still running in Windows (just has 0 TCP sockets momentarily),
                // do NOT trigger exit cleanup.
                if running_app_names.contains(&app) {
                    absent_ticks.remove(&app);
                    continue;
                }

                let ticks = absent_ticks.entry(app.clone()).or_insert(0);
                *ticks = ticks.saturating_add(1);
                if *ticks >= 5 {
                    self.mikrotik.handle_app_inactive(&app);
                    tracked.remove(&app);
                    absent_ticks.remove(&app);
                }
            }
        }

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
        let mut grouped_endpoints: HashMap<String, Vec<SocketEndpointSummary>> = HashMap::new();

        for (&pid, sockets) in &pid_sockets {
            let meta = pid_meta_cache
                .entry(pid)
                .or_insert_with(|| get_process_metadata(pid))
                .clone();
            let is_disallowed = is_app_matched(&meta.name, &wiresock_rules.disallowed_apps);

            let vpn_c = *pid_vpn_count.get(&pid).unwrap_or(&0);
            let dir_c = *pid_direct_count.get(&pid).unwrap_or(&0);
            let mt_vpn_c = *pid_mt_vpn_count.get(&pid).unwrap_or(&0);
            let mt_dir_c = *pid_mt_dir_count.get(&pid).unwrap_or(&0);

            let route_type = if mt_vpn_c > 0 && (mt_dir_c > 0 || dir_c > 0) {
                RouteType::HYBRID
            } else if mt_vpn_c > 0 {
                RouteType::MT_VPN
            } else if mt_dir_c > 0 {
                RouteType::MT_DIR
            } else if is_disallowed {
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

            // Distribute estimated per-socket speeds when EStats isn't available for this PID
            let mut pid_ep_list: Vec<SocketEndpointSummary> = Vec::with_capacity(sockets.len());
            let pid_has_estats = pid_estats_bytes.get(&pid).map_or(false, |&(i, o)| i > 0 || o > 0);
            let external_count = sockets
                .iter()
                .filter(|(_, ep)| !ep.remote.starts_with("127."))
                .count() as u64;
            let dist_count = if external_count > 0 {
                external_count
            } else {
                sockets.len() as u64
            };

            if !pid_has_estats && (down_spd > 0 || up_spd > 0) && dist_count > 0 {
                let est_down = down_spd / dist_count;
                let est_up = up_spd / dist_count;
                let mut cum_map = self.socket_cumulative_bytes.lock();
                for (key, ep) in sockets {
                    let mut ep_clone = ep.clone();
                    let is_loopback_ep = ep_clone.remote.starts_with("127.");
                    if ep_clone.is_estimated && (external_count == 0 || !is_loopback_ep) {
                        ep_clone.download_speed = est_down;
                        ep_clone.upload_speed = est_up;
                        let cum = cum_map.entry(key.clone()).or_insert(0);
                        *cum = cum.saturating_add(est_down.saturating_add(est_up));
                        ep_clone.total_bytes = *cum;
                    }
                    pid_ep_list.push(ep_clone);
                }
            } else {
                for (_, ep) in sockets {
                    pid_ep_list.push(ep.clone());
                }
            }

            let group_key = meta.name.to_lowercase();
            grouped_endpoints
                .entry(group_key.clone())
                .or_default()
                .extend(pid_ep_list);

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
                        || (existing.route_type == RouteType::MT_VPN && route_type == RouteType::MT_DIR)
                        || (existing.route_type == RouteType::MT_DIR && route_type == RouteType::MT_VPN)
                    {
                        existing.route_type = RouteType::HYBRID;
                    } else if existing.route_type == RouteType::IDLE {
                        existing.route_type = route_type;
                    } else if route_type == RouteType::MT_VPN || route_type == RouteType::MT_DIR {
                        existing.route_type = route_type;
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
                        top_endpoints: Vec::new(),
                    },
                );
            }
        }

        // Aggregate, deduplicate by remote endpoint, sort by activity/traffic, and take top 10 per app
        for (group_key, stats) in grouped.iter_mut() {
            if let Some(all_eps) = grouped_endpoints.remove(group_key) {
                let mut merged: HashMap<String, SocketEndpointSummary> = HashMap::new();
                for ep in all_eps {
                    if let Some(existing_ep) = merged.get_mut(&ep.remote) {
                        existing_ep.download_speed += ep.download_speed;
                        existing_ep.upload_speed += ep.upload_speed;
                        existing_ep.total_bytes += ep.total_bytes;
                        existing_ep.is_vpn = existing_ep.is_vpn || ep.is_vpn;
                        existing_ep.is_estimated = existing_ep.is_estimated && ep.is_estimated;
                        if ep.state == "ESTABLISHED" {
                            existing_ep.state = "ESTABLISHED".to_string();
                        }
                    } else {
                        merged.insert(ep.remote.clone(), ep);
                    }
                }
                let mut ep_vec: Vec<SocketEndpointSummary> = merged.into_values().collect();
                ep_vec.sort_by(|a, b| {
                    let a_spd = a.download_speed + a.upload_speed;
                    let b_spd = b.download_speed + b.upload_speed;
                    let a_ext = !a.remote.starts_with("127.");
                    let b_ext = !b.remote.starts_with("127.");
                    b_spd
                        .cmp(&a_spd)
                        .then_with(|| b_ext.cmp(&a_ext))
                        .then_with(|| b.total_bytes.cmp(&a.total_bytes))
                        .then_with(|| {
                            let a_est = a.state == "ESTABLISHED";
                            let b_est = b.state == "ESTABLISHED";
                            b_est.cmp(&a_est)
                        })
                        .then_with(|| a.remote.cmp(&b.remote))
                });
                stats.top_endpoints = ep_vec.into_iter().take(10).collect();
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
                } else {
                    for ep in &mut existing.top_endpoints {
                        ep.download_speed = 0;
                        ep.upload_speed = 0;
                        ep.state = "CLOSED".to_string();
                    }
                }
            } else {
                persisted.insert(key.clone(), stats.clone());
            }
        }

        // 2. For previously seen processes not active in this tick, zero instantaneous speeds (including endpoints!)
        for (key, stats) in persisted.iter_mut() {
            if !grouped.contains_key(key) {
                stats.download_speed = 0;
                stats.upload_speed = 0;
                stats.active_sockets = 0;
                for ep in &mut stats.top_endpoints {
                    ep.download_speed = 0;
                    ep.upload_speed = 0;
                    ep.state = "CLOSED".to_string();
                }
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

        let router_stats = if self.mikrotik.is_enabled() {
            Some(self.mikrotik.get_stats())
        } else {
            None
        };

        let payload = NetworkUpdatePayload {
            timestamp,
            global_download_speed: global_down_speed,
            global_upload_speed: global_up_speed,
            global_session_download: g_down_session,
            global_session_upload: g_up_session,
            is_elevated: self.is_elevated,
            active_connections_count: total_connections,
            active_processes_count: processes_stats.len(),
            processes: processes_stats,
            router_stats,
        };

        *self.last_payload.lock() = Some(payload.clone());
        payload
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
                tcp_row.dwLocalPort = row.dwLocalPort & 0xFFFF;
                tcp_row.dwRemoteAddr = row.dwRemoteAddr;
                tcp_row.dwRemotePort = row.dwRemotePort & 0xFFFF;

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

    /// Try to read TCP EStats for an established TCP connection.
    /// Reads Rw + Rod first; only returns Rod if EnableCollection is actually true.
    /// If not yet enabled, attempts SetPerTcpConnectionEStats (requires Admin) and re-reads.
    fn poll_tcp_estats(&self, tcp_row: &MIB_TCPROW_LH) -> Option<(u64, u64)> {
        unsafe {
            let mut rw_out = std::mem::zeroed::<TCP_ESTATS_DATA_RW_v0>();
            let rw_out_slice = std::slice::from_raw_parts_mut(
                &mut rw_out as *mut _ as *mut u8,
                std::mem::size_of::<TCP_ESTATS_DATA_RW_v0>(),
            );

            let mut rod = std::mem::zeroed::<TCP_ESTATS_DATA_ROD_v0>();
            let rod_slice = std::slice::from_raw_parts_mut(
                &mut rod as *mut _ as *mut u8,
                std::mem::size_of::<TCP_ESTATS_DATA_ROD_v0>(),
            );

            // Check if collection is already enabled on this socket
            let get_res = GetPerTcpConnectionEStats(
                tcp_row,
                TcpConnectionEstatsData,
                Some(rw_out_slice),
                0,
                None,
                0,
                Some(rod_slice),
                0,
            );

            if get_res == NO_ERROR.0 && bool::from(rw_out.EnableCollection) {
                if rod.DataBytesIn != u64::MAX && rod.DataBytesOut != u64::MAX {
                    return Some((rod.DataBytesIn, rod.DataBytesOut));
                }
            }

            // Enable EStats data collection if not yet enabled (requires elevation on Windows)
            let rw = TCP_ESTATS_DATA_RW_v0 {
                EnableCollection: true.into(),
            };
            let rw_slice = std::slice::from_raw_parts(
                &rw as *const _ as *const u8,
                std::mem::size_of::<TCP_ESTATS_DATA_RW_v0>(),
            );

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

            let mut rod2 = std::mem::zeroed::<TCP_ESTATS_DATA_ROD_v0>();
            let rod2_slice = std::slice::from_raw_parts_mut(
                &mut rod2 as *mut _ as *mut u8,
                std::mem::size_of::<TCP_ESTATS_DATA_ROD_v0>(),
            );

            let get_res2 = GetPerTcpConnectionEStats(
                tcp_row,
                TcpConnectionEstatsData,
                None,
                0,
                None,
                0,
                Some(rod2_slice),
                0,
            );

            if get_res2 == NO_ERROR.0 && rod2.DataBytesIn != u64::MAX && rod2.DataBytesOut != u64::MAX {
                Some((rod2.DataBytesIn, rod2.DataBytesOut))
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

/// Scan running OS processes in a single pass.
/// Returns (is_any_vpn_running, is_wiresock_running, running_exe_names_lowercase).
pub fn scan_running_processes() -> (bool, bool, HashSet<String>) {
    let mut pids = [0u32; 2048];
    let mut bytes_returned = 0u32;
    let mut any_vpn = false;
    let mut wiresock = false;
    let mut running_names = HashSet::new();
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
                            if let Some(fname) = std::path::Path::new(&path).file_name().and_then(|n| n.to_str()) {
                                running_names.insert(fname.to_string());
                            }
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
    (any_vpn, wiresock, running_names)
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
