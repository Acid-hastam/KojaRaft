use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::*;
use windows::Win32::Security::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::process_info::{get_process_metadata_with_fallback, ProcessMetadata};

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

#[derive(Clone, Hash, PartialEq, Eq)]
struct SocketKey {
    local_ip: u32,
    local_port: u16,
    remote_ip: u32,
    remote_port: u16,
}

struct TcpSocketRow {
    pid: u32,
    tcp_row: Option<MIB_TCPROW_LH>,
    local_ip: IpAddr,
    local_port: u16,
    remote_ip: IpAddr,
    remote_port: u16,
    is_estab: bool,
}

struct UdpSocketRow {
    pid: u32,
    local_ip: IpAddr,
    local_port: u16,
}

#[derive(Default)]
struct GroupRouteCounts {
    vpn: u32,
    direct: u32,
    mt_vpn: u32,
    mt_dir: u32,
    has_disallowed: bool,
}

pub struct NetworkMonitor {
    is_elevated: bool,
    tick_lock: Mutex<()>,
    last_tick_at: Mutex<Option<Instant>>,
    persisted_processes: Mutex<HashMap<String, ProcessNetworkStats>>,
    global_session_download: Mutex<u64>,
    global_session_upload: Mutex<u64>,
    last_socket_bytes: Mutex<HashMap<SocketKey, (u64, u64)>>,
    socket_cumulative_bytes: Mutex<HashMap<SocketKey, u64>>,
    tracked_active_apps: Mutex<HashSet<String>>,
    absent_app_ticks: Mutex<HashMap<String, u8>>,
    last_if_state: Mutex<Option<(u32, u64, u64)>>,
    last_payload: Mutex<Option<NetworkUpdatePayload>>,
    reset_requested: AtomicBool,
    mikrotik: Arc<crate::mikrotik_client::MikroTikManager>,
}

impl NetworkMonitor {
    pub fn new(mikrotik: Arc<crate::mikrotik_client::MikroTikManager>) -> Arc<Self> {
        let is_elevated = check_is_elevated();
        Arc::new(Self {
            is_elevated,
            tick_lock: Mutex::new(()),
            last_tick_at: Mutex::new(None),
            persisted_processes: Mutex::new(HashMap::new()),
            global_session_download: Mutex::new(0),
            global_session_upload: Mutex::new(0),
            last_socket_bytes: Mutex::new(HashMap::new()),
            socket_cumulative_bytes: Mutex::new(HashMap::new()),
            tracked_active_apps: Mutex::new(HashSet::new()),
            absent_app_ticks: Mutex::new(HashMap::new()),
            last_if_state: Mutex::new(None),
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

    /// Perform a sampling tick and return the complete payload.
    /// Guarded by `tick_lock` so concurrent callers can never consume deltas twice.
    pub fn tick(&self) -> NetworkUpdatePayload {
        let _tick_guard = self.tick_lock.lock();

        let reset_this_tick = self.reset_requested.swap(false, Ordering::SeqCst);
        if reset_this_tick {
            self.persisted_processes.lock().clear();
            *self.global_session_download.lock() = 0;
            *self.global_session_upload.lock() = 0;
            // Intentionally keep last_socket_bytes and last_if_state baselines intact
            // so open sockets only count bytes transferred AFTER the reset.
            self.socket_cumulative_bytes.lock().clear();
            self.tracked_active_apps.lock().clear();
            self.absent_app_ticks.lock().clear();
        }

        let now = Instant::now();
        let elapsed_secs = {
            let mut last_t = self.last_tick_at.lock();
            let secs = last_t
                .map(|prev| now.duration_since(prev).as_secs_f64())
                .unwrap_or(1.0);
            *last_t = Some(now);
            secs.max(0.2)
        };

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // 1. Get global interface throughput delta (64-bit counters, adapter-switch safe)
        let (if_down_delta, if_up_delta) = self.get_interface_deltas();

        // 2. Scan active sockets (IPv4 + IPv6 TCP & UDP), VPN adapters, Windows proxy, and visible desktop apps
        let (active_tcp, listen_ports_by_pid) = self.get_active_tcp_connections();
        let active_udp = self.get_active_udp_sockets();
        let proc_scan = scan_running_processes();
        let visible_window_pids = get_visible_window_pids();
        let wiresock_rules = get_wiresock_rules(proc_scan.is_wiresock_running);
        let vpn_adapter_ips = detect_vpn_adapter_ips();
        let system_proxy_ports = get_windows_system_proxy_ports();
        let has_system_proxy = !system_proxy_ports.is_empty();

        // Active local proxy listening ports owned by known VPN/proxy executables + Windows System Proxy
        let mut vpn_proxy_listen_ports: HashSet<u16> = system_proxy_ports;
        for pid in &proc_scan.vpn_pids {
            if let Some(ports) = listen_ports_by_pid.get(pid) {
                for &p in ports {
                    vpn_proxy_listen_ports.insert(p);
                }
            }
        }

        let any_vpn_active = proc_scan.is_any_vpn_running
            || wiresock_rules.is_connected
            || !vpn_adapter_ips.is_empty()
            || has_system_proxy;

        // 3. Collect TCP socket endpoints and route info grouped by PID
        let mut pid_meta_cache: HashMap<u32, ProcessMetadata> = HashMap::new();
        let mut pid_sockets: HashMap<u32, Vec<(Option<SocketKey>, SocketEndpointSummary)>> =
            HashMap::new();
        let mut pid_vpn_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_direct_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_mt_vpn_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_mt_dir_count: HashMap<u32, u32> = HashMap::new();
        let mut pid_estats_bytes: HashMap<u32, (u64, u64)> = HashMap::new();

        let mut current_socket_bytes = HashMap::new();
        let mut total_estats_in = 0u64;
        let mut total_estats_out = 0u64;
        let mut total_external_estats_in = 0u64;
        let mut total_external_estats_out = 0u64;

        let prev_socket_bytes = self.last_socket_bytes.lock().clone();
        let mut cum_map = self.socket_cumulative_bytes.lock();

        for row in &active_tcp {
            if row.remote_ip.is_unspecified() || row.remote_port == 0 {
                continue;
            }

            let meta = pid_meta_cache
                .entry(row.pid)
                .or_insert_with(|| {
                    get_process_metadata_with_fallback(row.pid, Some(&proc_scan.pid_names))
                })
                .clone();
            let is_disallowed = is_app_matched(&meta.name, &wiresock_rules.disallowed_apps);

            let mt_route = match row.remote_ip {
                IpAddr::V4(v4) => {
                    self.mikrotik.handle_socket_seen(&meta.name, v4);
                    self.mikrotik.check_route(v4)
                }
                IpAddr::V6(_) => None,
            };

            let is_vpn = if let Some(mt) = mt_route {
                mt == RouteType::MT_VPN
            } else if is_disallowed {
                false
            } else {
                is_vpn_or_proxy_endpoint(
                    row.local_ip,
                    row.remote_ip,
                    row.remote_port,
                    &meta.name,
                    any_vpn_active,
                    &wiresock_rules,
                    &vpn_adapter_ips,
                    &vpn_proxy_listen_ports,
                )
            };

            if let Some(mt) = mt_route {
                if mt == RouteType::MT_VPN {
                    *pid_mt_vpn_count.entry(row.pid).or_insert(0) += 1;
                } else if mt == RouteType::MT_DIR {
                    *pid_mt_dir_count.entry(row.pid).or_insert(0) += 1;
                }
            } else if is_vpn {
                *pid_vpn_count.entry(row.pid).or_insert(0) += 1;
            } else if !row.remote_ip.is_unspecified() && !row.remote_ip.is_loopback() {
                *pid_direct_count.entry(row.pid).or_insert(0) += 1;
            }

            let sock_key = match (row.local_ip, row.remote_ip) {
                (IpAddr::V4(l4), IpAddr::V4(r4)) => Some(SocketKey {
                    local_ip: u32::from_be_bytes(l4.octets()),
                    local_port: row.local_port,
                    remote_ip: u32::from_be_bytes(r4.octets()),
                    remote_port: row.remote_port,
                }),
                _ => None,
            };

            let mut socket_down_delta = 0u64;
            let mut socket_up_delta = 0u64;
            let mut socket_tot = sock_key
                .as_ref()
                .and_then(|k| cum_map.get(k).copied())
                .unwrap_or(0);
            let mut socket_estats_ok = false;

            if row.is_estab {
                if let (Some(tcp_row), Some(key)) = (&row.tcp_row, &sock_key) {
                    if let Some((bytes_in, bytes_out, newly_enabled)) =
                        self.poll_tcp_estats(tcp_row)
                    {
                        socket_estats_ok = true;
                        current_socket_bytes.insert(key.clone(), (bytes_in, bytes_out));

                        if let Some(&(last_in, last_out)) = prev_socket_bytes.get(key) {
                            let delta_in = bytes_in.saturating_sub(last_in);
                            let delta_out = bytes_out.saturating_sub(last_out);
                            if (delta_in > 0 || delta_out > 0)
                                && delta_in < 50_000_000_000
                                && delta_out < 50_000_000_000
                            {
                                let entry = pid_estats_bytes.entry(row.pid).or_insert((0, 0));
                                entry.0 = entry.0.saturating_add(delta_in);
                                entry.1 = entry.1.saturating_add(delta_out);
                                total_estats_in = total_estats_in.saturating_add(delta_in);
                                total_estats_out = total_estats_out.saturating_add(delta_out);

                                if !row.remote_ip.is_loopback() {
                                    total_external_estats_in =
                                        total_external_estats_in.saturating_add(delta_in);
                                    total_external_estats_out =
                                        total_external_estats_out.saturating_add(delta_out);
                                }

                                socket_down_delta = delta_in;
                                socket_up_delta = delta_out;
                            }
                        }

                        let cum = cum_map.entry(key.clone()).or_insert(0);
                        *cum = cum.saturating_add(socket_down_delta.saturating_add(socket_up_delta));
                        if newly_enabled
                            && !reset_this_tick
                            && *cum == 0
                            && (bytes_in > 0 || bytes_out > 0)
                            && bytes_in < 50_000_000_000_000
                            && bytes_out < 50_000_000_000_000
                        {
                            *cum = bytes_in.saturating_add(bytes_out);
                        }
                        socket_tot = *cum;
                    }
                }
            }

            let state_str = if row.is_estab {
                "ESTABLISHED"
            } else {
                "ACTIVE"
            };
            let summary = SocketEndpointSummary {
                local: format_addr_port(row.local_ip, row.local_port),
                remote: format_addr_port(row.remote_ip, row.remote_port),
                protocol: "TCP".to_string(),
                is_vpn,
                state: state_str.to_string(),
                download_speed: normalize_rate(socket_down_delta, elapsed_secs),
                upload_speed: normalize_rate(socket_up_delta, elapsed_secs),
                total_bytes: socket_tot,
                is_estimated: !socket_estats_ok,
            };
            pid_sockets
                .entry(row.pid)
                .or_default()
                .push((sock_key, summary));
        }

        // Prune closed sockets from cumulative map
        cum_map.retain(|k, _| current_socket_bytes.contains_key(k));
        drop(cum_map);
        *self.last_socket_bytes.lock() = current_socket_bytes;

        // Track PIDs that have UDP sockets (critical for TeamSpeak, Discord voice, QUIC, games)
        let mut udp_pids: HashSet<u32> = HashSet::new();
        for udp in &active_udp {
            if udp.local_port == 0 {
                continue;
            }
            let meta = pid_meta_cache
                .entry(udp.pid)
                .or_insert_with(|| {
                    get_process_metadata_with_fallback(udp.pid, Some(&proc_scan.pid_names))
                })
                .clone();
            if is_system_noise_process(&meta.name, &meta.exe_path) {
                continue;
            }
            udp_pids.insert(udp.pid);

            let is_bound_vpn_if =
                !udp.local_ip.is_unspecified() && vpn_adapter_ips.contains(&udp.local_ip);
            let is_udp_vpn = is_bound_vpn_if
                || infer_app_vpn_fallback(&meta.name, any_vpn_active, &wiresock_rules)
                    == Some(true);

            // Only surface UDP endpoints in top_endpoints if they aren't flooding dozens of OS ports
            let eps = pid_sockets.entry(udp.pid).or_default();
            if eps.len() < 10 {
                let addr_str = format_addr_port(udp.local_ip, udp.local_port);
                eps.push((
                    None,
                    SocketEndpointSummary {
                        local: addr_str.clone(),
                        remote: format!("udp://{}", addr_str),
                        protocol: "UDP".to_string(),
                        is_vpn: is_udp_vpn,
                        state: "ESTABLISHED".to_string(),
                        download_speed: 0,
                        upload_speed: 0,
                        total_bytes: 0,
                        is_estimated: true,
                    },
                ));
            }
        }

        // Also ensure open user-facing desktop apps (with visible windows) are present even at 0 B/s
        let mut observed_pids: HashSet<u32> = pid_sockets.keys().copied().collect();
        for &win_pid in &visible_window_pids {
            if win_pid <= 4 {
                continue;
            }
            let meta = pid_meta_cache
                .entry(win_pid)
                .or_insert_with(|| {
                    get_process_metadata_with_fallback(win_pid, Some(&proc_scan.pid_names))
                })
                .clone();
            if !is_system_noise_process(&meta.name, &meta.exe_path) {
                observed_pids.insert(win_pid);
            }
        }

        // On-App-Exit Auto Cleanup: 3-second grace period across any tracked app
        // (covers both apps with active sockets and running apps with cleanup_on_exit enabled)
        let active_tracked_apps: HashSet<String> = observed_pids
            .iter()
            .filter_map(|pid| pid_meta_cache.get(pid).map(|m| m.name.to_ascii_lowercase()))
            .collect();

        {
            let mut tracked = self.tracked_active_apps.lock();
            let mut absent_ticks = self.absent_app_ticks.lock();

            for app in &active_tracked_apps {
                tracked.insert(app.clone());
                absent_ticks.remove(app);
            }

            // Ensure any already-running app whose cleanup_on_exit rule was toggled on is tracked
            for (app_lower, rule) in self.mikrotik.get_app_rules() {
                if rule.enabled && rule.cleanup_on_exit && proc_scan.running_names.contains(&app_lower) {
                    tracked.insert(app_lower);
                }
            }

            let tracked_snapshot: Vec<String> = tracked.iter().cloned().collect();
            for app in tracked_snapshot {
                if active_tracked_apps.contains(&app) || proc_scan.running_names.contains(&app) {
                    absent_ticks.remove(&app);
                    continue;
                }
                let ticks = absent_ticks.entry(app.clone()).or_insert(0);
                *ticks = ticks.saturating_add(1);
                if *ticks >= 3 {
                    self.mikrotik.handle_app_inactive(&app);
                    tracked.remove(&app);
                    absent_ticks.remove(&app);
                }
            }
        }

        let total_connections = active_tcp.len() + active_udp.len();

        // 4. Global bandwidth deltas & normalized per-second speeds
        let use_estats = total_estats_in > 0 || total_estats_out > 0;
        let global_down_delta = if use_estats {
            total_external_estats_in.max(if_down_delta)
        } else {
            if_down_delta
        };
        let global_up_delta = if use_estats {
            total_external_estats_out.max(if_up_delta)
        } else {
            if_up_delta
        };

        let global_down_speed = normalize_rate(global_down_delta, elapsed_secs);
        let global_up_speed = normalize_rate(global_up_delta, elapsed_secs);

        {
            let mut g_down = self.global_session_download.lock();
            let mut g_up = self.global_session_upload.lock();
            *g_down = g_down.saturating_add(global_down_delta);
            *g_up = g_up.saturating_add(global_up_delta);
        }

        // Weight non-admin fallback primarily across established TCP non-loopback sockets
        let mut pid_weights: HashMap<u32, u32> = HashMap::new();
        let mut total_weight: u32 = 0;
        for (&pid, sockets) in &pid_sockets {
            let estab_ext = sockets
                .iter()
                .filter(|(_, ep)| {
                    ep.protocol == "TCP"
                        && ep.state == "ESTABLISHED"
                        && !ep.remote.starts_with("127.")
                })
                .count() as u32;
            let w = if estab_ext > 0 {
                estab_ext
            } else {
                sockets
                    .iter()
                    .filter(|(_, ep)| ep.protocol == "TCP" && ep.state == "ESTABLISHED")
                    .count() as u32
            };
            if w > 0 {
                pid_weights.insert(pid, w);
                total_weight += w;
            }
        }
        if total_weight == 0 {
            for (&pid, sockets) in &pid_sockets {
                let w = sockets.len() as u32;
                pid_weights.insert(pid, w);
                total_weight += w;
            }
        }

        let mut grouped: HashMap<String, ProcessNetworkStats> = HashMap::new();
        let mut grouped_endpoints: HashMap<String, Vec<SocketEndpointSummary>> = HashMap::new();
        let mut group_routes: HashMap<String, GroupRouteCounts> = HashMap::new();

        for pid in observed_pids {
            let meta = pid_meta_cache
                .entry(pid)
                .or_insert_with(|| {
                    get_process_metadata_with_fallback(pid, Some(&proc_scan.pid_names))
                })
                .clone();
            let is_disallowed = is_app_matched(&meta.name, &wiresock_rules.disallowed_apps);

            let sockets_opt = pid_sockets.get(&pid);
            let socket_count = sockets_opt.map(|s| s.len() as u32).unwrap_or(0);

            let vpn_c = *pid_vpn_count.get(&pid).unwrap_or(&0);
            let dir_c = *pid_direct_count.get(&pid).unwrap_or(&0);
            let mt_vpn_c = *pid_mt_vpn_count.get(&pid).unwrap_or(&0);
            let mt_dir_c = *pid_mt_dir_count.get(&pid).unwrap_or(&0);

            let (down_delta, up_delta) = if socket_count == 0 {
                (0, 0)
            } else if use_estats {
                pid_estats_bytes.get(&pid).copied().unwrap_or((0, 0))
            } else if total_weight > 0 {
                let weight = *pid_weights.get(&pid).unwrap_or(&0) as f64 / total_weight as f64;
                let d = (global_down_delta as f64 * weight).round() as u64;
                let u = (global_up_delta as f64 * weight).round() as u64;
                (d, u)
            } else {
                (0, 0)
            };

            let down_spd = normalize_rate(down_delta, elapsed_secs);
            let up_spd = normalize_rate(up_delta, elapsed_secs);
            let is_noise = is_system_noise_process(&meta.name, &meta.exe_path);

            let mut pid_ep_list: Vec<SocketEndpointSummary> = Vec::with_capacity(socket_count as usize);
            if let Some(sockets) = sockets_opt {
                let pid_has_estats = pid_estats_bytes
                    .get(&pid)
                    .map_or(false, |&(i, o)| i > 0 || o > 0);
                let tcp_estab_ext = sockets
                    .iter()
                    .filter(|(_, ep)| {
                        ep.protocol == "TCP"
                            && ep.state == "ESTABLISHED"
                            && !ep.remote.starts_with("127.")
                    })
                    .count() as u64;
                let tcp_ext = sockets
                    .iter()
                    .filter(|(_, ep)| ep.protocol == "TCP" && !ep.remote.starts_with("127."))
                    .count() as u64;
                let dist_count = if tcp_estab_ext > 0 {
                    tcp_estab_ext
                } else if tcp_ext > 0 {
                    tcp_ext
                } else {
                    sockets.len() as u64
                };

                if !pid_has_estats && (down_delta > 0 || up_delta > 0) && dist_count > 0 {
                    let est_down_delta = down_delta / dist_count;
                    let est_up_delta = up_delta / dist_count;
                    let est_down_spd = normalize_rate(est_down_delta, elapsed_secs);
                    let est_up_spd = normalize_rate(est_up_delta, elapsed_secs);
                    let mut cum_map = self.socket_cumulative_bytes.lock();
                    for (key_opt, ep) in sockets {
                        let mut ep_clone = ep.clone();
                        let is_loopback_ep = ep_clone.remote.starts_with("127.");
                        let use_for_dist = if tcp_estab_ext > 0 {
                            ep_clone.protocol == "TCP"
                                && ep_clone.state == "ESTABLISHED"
                                && !is_loopback_ep
                        } else if tcp_ext > 0 {
                            ep_clone.protocol == "TCP" && !is_loopback_ep
                        } else {
                            true
                        };
                        if ep_clone.is_estimated && use_for_dist {
                            ep_clone.download_speed = est_down_spd;
                            ep_clone.upload_speed = est_up_spd;
                            if let Some(key) = key_opt {
                                let cum = cum_map.entry(key.clone()).or_insert(0);
                                *cum = cum.saturating_add(est_down_delta.saturating_add(est_up_delta));
                                ep_clone.total_bytes = *cum;
                            }
                        }
                        pid_ep_list.push(ep_clone);
                    }
                } else {
                    for (_, ep) in sockets {
                        pid_ep_list.push(ep.clone());
                    }
                }
            }

            let group_key = meta.name.to_lowercase();
            grouped_endpoints
                .entry(group_key.clone())
                .or_default()
                .extend(pid_ep_list);

            let rc = group_routes.entry(group_key.clone()).or_default();
            rc.vpn += vpn_c;
            rc.direct += dir_c;
            rc.mt_vpn += mt_vpn_c;
            rc.mt_dir += mt_dir_c;
            rc.has_disallowed |= is_disallowed;

            // Count UDP sockets bound to VPN adapter as VPN evidence
            if udp_pids.contains(&pid) {
                if let Some(sockets) = sockets_opt {
                    for (_, ep) in sockets {
                        if ep.protocol == "UDP" && ep.is_vpn {
                            rc.vpn += 1;
                        }
                    }
                }
            }

            if let Some(existing) = grouped.get_mut(&group_key) {
                existing.download_speed = existing.download_speed.saturating_add(down_spd);
                existing.upload_speed = existing.upload_speed.saturating_add(up_spd);
                existing.session_download = existing.session_download.saturating_add(down_delta);
                existing.session_upload = existing.session_upload.saturating_add(up_delta);
                existing.memory_bytes = existing.memory_bytes.saturating_add(meta.memory_bytes);
                existing.active_sockets += socket_count;
                if existing.icon_base64.is_none() && meta.icon_base64.is_some() {
                    existing.icon_base64 = meta.icon_base64;
                }
                if existing.exe_path.is_empty() && !meta.exe_path.is_empty() {
                    existing.exe_path = meta.exe_path;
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
                        session_download: down_delta,
                        session_upload: up_delta,
                        route_type: RouteType::IDLE,
                        active_sockets: socket_count,
                        is_system_noise: is_noise,
                        top_endpoints: Vec::new(),
                    },
                );
            }
        }

        // Derive accurate group route_type (with WireSock/VPN/loopback fallback for apps like Antigravity & TeamSpeak)
        for (group_key, stats) in grouped.iter_mut() {
            if let Some(rc) = group_routes.get(group_key) {
                let any_vpn = rc.vpn + rc.mt_vpn;
                let any_dir = rc.direct + rc.mt_dir;
                stats.route_type = if any_vpn > 0 && any_dir > 0 {
                    RouteType::HYBRID
                } else if rc.mt_vpn > 0 {
                    RouteType::MT_VPN
                } else if rc.mt_dir > 0 {
                    RouteType::MT_DIR
                } else if rc.has_disallowed && any_vpn == 0 {
                    RouteType::DIRECT
                } else if rc.vpn > 0 {
                    RouteType::VPN
                } else if rc.direct > 0 {
                    RouteType::DIRECT
                } else {
                    match infer_app_vpn_fallback(&stats.name, any_vpn_active, &wiresock_rules) {
                        Some(true) => RouteType::VPN,
                        Some(false) => RouteType::DIRECT,
                        None => RouteType::IDLE,
                    }
                };
            }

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
                    let a_tcp = a.protocol == "TCP";
                    let b_tcp = b.protocol == "TCP";
                    let a_ext = !a.remote.starts_with("127.");
                    let b_ext = !b.remote.starts_with("127.");
                    b_tcp
                        .cmp(&a_tcp)
                        .then_with(|| b_ext.cmp(&a_ext))
                        .then_with(|| b.total_bytes.cmp(&a.total_bytes))
                        .then_with(|| {
                            let a_est = a.state == "ESTABLISHED";
                            let b_est = b.state == "ESTABLISHED";
                            b_est.cmp(&a_est)
                        })
                        .then_with(|| a.remote.cmp(&b.remote))
                });
                stats.top_endpoints = ep_vec.into_iter().take(16).collect();
            }
        }

        let mut persisted = self.persisted_processes.lock();

        // 1. Update persisted cache and monotonically accumulate session deltas
        for (key, stats) in &grouped {
            if let Some(existing) = persisted.get_mut(key) {
                existing.pid = stats.pid;
                existing.download_speed = stats.download_speed;
                existing.upload_speed = stats.upload_speed;
                existing.session_download = existing
                    .session_download
                    .saturating_add(stats.session_download);
                existing.session_upload =
                    existing.session_upload.saturating_add(stats.session_upload);
                existing.memory_bytes = stats.memory_bytes;
                existing.active_sockets = stats.active_sockets;
                // Preserve prior non-IDLE route classification if app momentarily only has loopback/0 sockets
                if stats.route_type != RouteType::IDLE {
                    existing.route_type = stats.route_type;
                }
                if existing.icon_base64.is_none() && stats.icon_base64.is_some() {
                    existing.icon_base64 = stats.icon_base64.clone();
                }
                if existing.exe_path.is_empty() && !stats.exe_path.is_empty() {
                    existing.exe_path = stats.exe_path.clone();
                }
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

        // 2. For previously seen processes not in current grouped tick, zero instantaneous speeds
        //    and drop closed apps ONLY if they transferred 0 session bytes (keep all running or >0 B apps).
        persisted.retain(|key, stats| {
            if grouped.contains_key(key) {
                return true;
            }
            let has_usage = stats.session_download + stats.session_upload > 0;
            let still_running = proc_scan.running_names.contains(key);
            if !has_usage && !still_running {
                return false;
            }
            stats.download_speed = 0;
            stats.upload_speed = 0;
            stats.active_sockets = 0;
            for ep in &mut stats.top_endpoints {
                ep.download_speed = 0;
                ep.upload_speed = 0;
                ep.state = "CLOSED".to_string();
            }
            true
        });

        // 3. Return all tracked processes (both active & idle/0-usage open apps)
        let mut processes_stats: Vec<ProcessNetworkStats> = persisted.values().cloned().collect();

        // Sort processes: by active speed desc, then session total desc, then name
        processes_stats.sort_by(|a, b| {
            let a_active = a.download_speed + a.upload_speed;
            let b_active = b.download_speed + b.upload_speed;
            b_active
                .cmp(&a_active)
                .then_with(|| {
                    (b.session_download + b.session_upload)
                        .cmp(&(a.session_download + a.session_upload))
                })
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

    /// Read 64-bit interface throughput delta from the primary internet-facing network adapter.
    fn get_interface_deltas(&self) -> (u64, u64) {
        unsafe {
            let mut best_index: u32 = 0;
            let dest_ip = u32::from_be_bytes([8, 8, 8, 8]);
            let _ = GetBestInterface(dest_ip, &mut best_index);

            let mut current_if: u32 = 0;
            let mut total_in: u64 = 0;
            let mut total_out: u64 = 0;
            let mut found = false;

            if best_index > 0 {
                let mut row: MIB_IF_ROW2 = std::mem::zeroed();
                row.InterfaceIndex = best_index;
                if GetIfEntry2(&mut row) == NO_ERROR {
                    current_if = best_index;
                    total_in = row.InOctets;
                    total_out = row.OutOctets;
                    found = true;
                }
            }

            if !found {
                let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
                if GetIfTable2(&mut table_ptr) == NO_ERROR && !table_ptr.is_null() {
                    let table = &*table_ptr;
                    let rows =
                        std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);

                    for row in rows {
                        if row.OperStatus != IfOperStatusUp || row.Type == 24 {
                            continue;
                        }
                        let desc = utf16_slice_to_lower(&row.Description);
                        if desc.contains("hyper-v")
                            || desc.contains("wsl")
                            || desc.contains("vmware")
                            || desc.contains("virtualbox")
                            || desc.contains("loopback")
                        {
                            continue;
                        }
                        if (row.Type == 6 || row.Type == 71 || row.Type == 131 || row.Type == 53)
                            && row.InOctets > total_in
                        {
                            current_if = row.InterfaceIndex;
                            total_in = row.InOctets;
                            total_out = row.OutOctets;
                            found = true;
                        }
                    }

                    FreeMibTable(table_ptr as *const c_void);
                }
            }

            if !found {
                return (0, 0);
            }

            let mut last_opt = self.last_if_state.lock();
            let deltas = match *last_opt {
                Some((prev_if, prev_in, prev_out)) if prev_if == current_if => {
                    let d_in = total_in.saturating_sub(prev_in);
                    let d_out = total_out.saturating_sub(prev_out);
                    (d_in, d_out)
                }
                _ => (0, 0),
            };

            *last_opt = Some((current_if, total_in, total_out));
            deltas
        }
    }

    /// Retrieve active IPv4 & IPv6 TCP sockets (excluding CLOSED/LISTEN/TIME_WAIT/DELETE_TCB)
    /// and a map of PID -> listening ports.
    fn get_active_tcp_connections(&self) -> (Vec<TcpSocketRow>, HashMap<u32, Vec<u16>>) {
        let mut results = Vec::new();
        let mut listen_ports: HashMap<u32, Vec<u16>> = HashMap::new();

        unsafe {
            // IPv4 TCP
            let mut size: u32 = 0;
            let _ = GetExtendedTcpTable(
                None,
                &mut size,
                false,
                AF_INET.0 as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            if size > 0 {
                let mut buffer: Vec<u8> = vec![0; size as usize];
                if GetExtendedTcpTable(
                    Some(buffer.as_mut_ptr() as *mut c_void),
                    &mut size,
                    false,
                    AF_INET.0 as u32,
                    TCP_TABLE_OWNER_PID_ALL,
                    0,
                ) == NO_ERROR.0
                {
                    let table = &*(buffer.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                    let rows = std::slice::from_raw_parts(
                        table.table.as_ptr(),
                        table.dwNumEntries as usize,
                    );

                    for row in rows {
                        let pid = row.dwOwningPid;
                        if pid == 0 {
                            continue;
                        }
                        let local_port = u16::from_be(row.dwLocalPort as u16);

                        if row.dwState == 2 {
                            if local_port > 0 {
                                listen_ports.entry(pid).or_default().push(local_port);
                            }
                            continue;
                        }

                        if row.dwState == 1
                            || row.dwState == 11
                            || row.dwState == 12
                            || row.dwRemoteAddr == 0
                        {
                            continue;
                        }

                        let local_ip = Ipv4Addr::from(u32::from_be(row.dwLocalAddr));
                        let remote_ip = Ipv4Addr::from(u32::from_be(row.dwRemoteAddr));
                        let remote_port = u16::from_be(row.dwRemotePort as u16);
                        if remote_ip.is_unspecified() || remote_port == 0 {
                            continue;
                        }

                        let is_estab = row.dwState == 5;
                        let mut tcp_row: MIB_TCPROW_LH = std::mem::zeroed();
                        tcp_row.Anonymous.dwState = row.dwState;
                        tcp_row.dwLocalAddr = row.dwLocalAddr;
                        tcp_row.dwLocalPort = row.dwLocalPort & 0xFFFF;
                        tcp_row.dwRemoteAddr = row.dwRemoteAddr;
                        tcp_row.dwRemotePort = row.dwRemotePort & 0xFFFF;

                        results.push(TcpSocketRow {
                            pid,
                            tcp_row: Some(tcp_row),
                            local_ip: IpAddr::V4(local_ip),
                            local_port,
                            remote_ip: IpAddr::V4(remote_ip),
                            remote_port,
                            is_estab,
                        });
                    }
                }
            }

            // IPv6 TCP
            let mut size6: u32 = 0;
            let _ = GetExtendedTcpTable(
                None,
                &mut size6,
                false,
                AF_INET6.0 as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            if size6 > 0 {
                let mut buffer6: Vec<u8> = vec![0; size6 as usize];
                if GetExtendedTcpTable(
                    Some(buffer6.as_mut_ptr() as *mut c_void),
                    &mut size6,
                    false,
                    AF_INET6.0 as u32,
                    TCP_TABLE_OWNER_PID_ALL,
                    0,
                ) == NO_ERROR.0
                {
                    let table = &*(buffer6.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
                    let rows = std::slice::from_raw_parts(
                        table.table.as_ptr(),
                        table.dwNumEntries as usize,
                    );

                    for row in rows {
                        let pid = row.dwOwningPid;
                        if pid == 0 {
                            continue;
                        }
                        let local_port = u16::from_be(row.dwLocalPort as u16);

                        if row.dwState == 2 {
                            if local_port > 0 {
                                listen_ports.entry(pid).or_default().push(local_port);
                            }
                            continue;
                        }

                        if row.dwState == 1 || row.dwState == 11 || row.dwState == 12 {
                            continue;
                        }

                        let local_ip = Ipv6Addr::from(row.ucLocalAddr);
                        let remote_ip = Ipv6Addr::from(row.ucRemoteAddr);
                        let remote_port = u16::from_be(row.dwRemotePort as u16);
                        if remote_ip.is_unspecified() || remote_port == 0 {
                            continue;
                        }

                        results.push(TcpSocketRow {
                            pid,
                            tcp_row: None,
                            local_ip: IpAddr::V6(local_ip),
                            local_port,
                            remote_ip: IpAddr::V6(remote_ip),
                            remote_port,
                            is_estab: row.dwState == 5,
                        });
                    }
                }
            }
        }

        (results, listen_ports)
    }

    /// Retrieve active IPv4 & IPv6 UDP sockets (essential for TeamSpeak, Discord voice, QUIC, games)
    fn get_active_udp_sockets(&self) -> Vec<UdpSocketRow> {
        let mut results = Vec::new();
        unsafe {
            // IPv4 UDP
            let mut size: u32 = 0;
            let _ = GetExtendedUdpTable(
                None,
                &mut size,
                false,
                AF_INET.0 as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );
            if size > 0 {
                let mut buffer: Vec<u8> = vec![0; size as usize];
                if GetExtendedUdpTable(
                    Some(buffer.as_mut_ptr() as *mut c_void),
                    &mut size,
                    false,
                    AF_INET.0 as u32,
                    UDP_TABLE_OWNER_PID,
                    0,
                ) == NO_ERROR.0
                {
                    let table = &*(buffer.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
                    let rows = std::slice::from_raw_parts(
                        table.table.as_ptr(),
                        table.dwNumEntries as usize,
                    );
                    for row in rows {
                        if row.dwOwningPid == 0 {
                            continue;
                        }
                        results.push(UdpSocketRow {
                            pid: row.dwOwningPid,
                            local_ip: IpAddr::V4(Ipv4Addr::from(u32::from_be(row.dwLocalAddr))),
                            local_port: u16::from_be(row.dwLocalPort as u16),
                        });
                    }
                }
            }

            // IPv6 UDP
            let mut size6: u32 = 0;
            let _ = GetExtendedUdpTable(
                None,
                &mut size6,
                false,
                AF_INET6.0 as u32,
                UDP_TABLE_OWNER_PID,
                0,
            );
            if size6 > 0 {
                let mut buffer6: Vec<u8> = vec![0; size6 as usize];
                if GetExtendedUdpTable(
                    Some(buffer6.as_mut_ptr() as *mut c_void),
                    &mut size6,
                    false,
                    AF_INET6.0 as u32,
                    UDP_TABLE_OWNER_PID,
                    0,
                ) == NO_ERROR.0
                {
                    let table = &*(buffer6.as_ptr() as *const MIB_UDP6TABLE_OWNER_PID);
                    let rows = std::slice::from_raw_parts(
                        table.table.as_ptr(),
                        table.dwNumEntries as usize,
                    );
                    for row in rows {
                        if row.dwOwningPid == 0 {
                            continue;
                        }
                        results.push(UdpSocketRow {
                            pid: row.dwOwningPid,
                            local_ip: IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
                            local_port: u16::from_be(row.dwLocalPort as u16),
                        });
                    }
                }
            }
        }
        results
    }

    /// Try to read TCP EStats for an established IPv4 TCP connection.
    fn poll_tcp_estats(&self, tcp_row: &MIB_TCPROW_LH) -> Option<(u64, u64, bool)> {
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
                    return Some((rod.DataBytesIn, rod.DataBytesOut, false));
                }
            }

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

            if get_res2 == NO_ERROR.0 && rod2.DataBytesIn != u64::MAX && rod2.DataBytesOut != u64::MAX
            {
                Some((rod2.DataBytesIn, rod2.DataBytesOut, true))
            } else {
                None
            }
        }
    }
}

fn format_addr_port(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V4(v4) => format!("{}:{}", v4, port),
        IpAddr::V6(v6) => format!("[{}]:{}", v6, port),
    }
}

fn normalize_rate(delta_bytes: u64, elapsed_secs: f64) -> u64 {
    if delta_bytes == 0 {
        return 0;
    }
    ((delta_bytes as f64) / elapsed_secs.max(0.2)).round() as u64
}

fn utf16_slice_to_lower(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).to_ascii_lowercase()
}

/// Enumerate PIDs that currently own a visible titled desktop window.
fn get_visible_window_pids() -> HashSet<u32> {
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 {
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid > 4 {
                    let set = &mut *(lparam.0 as *mut HashSet<u32>);
                    set.insert(pid);
                }
            }
        }
        TRUE
    }

    let mut pids = HashSet::new();
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut pids as *mut _ as isize));
    }
    pids
}

/// Read Windows System Proxy listening ports from HKCU Internet Settings if ProxyEnable == 1.
fn get_windows_system_proxy_ports() -> HashSet<u16> {
    let mut ports = HashSet::new();
    unsafe {
        let subkey: Vec<u16> =
            "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings\0"
                .encode_utf16()
                .collect();
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return ports;
        }

        let enable_name: Vec<u16> = "ProxyEnable\0".encode_utf16().collect();
        let mut enable_val: u32 = 0;
        let mut enable_size: u32 = std::mem::size_of::<u32>() as u32;
        let mut reg_type = REG_VALUE_TYPE::default();
        let enabled = RegQueryValueExW(
            hkey,
            PCWSTR(enable_name.as_ptr()),
            None,
            Some(&mut reg_type),
            Some(&mut enable_val as *mut _ as *mut u8),
            Some(&mut enable_size),
        ) == ERROR_SUCCESS
            && reg_type == REG_DWORD
            && enable_val != 0;

        if enabled {
            let server_name: Vec<u16> = "ProxyServer\0".encode_utf16().collect();
            let mut buf = [0u16; 512];
            let mut buf_bytes: u32 = (buf.len() * 2) as u32;
            let mut srv_type = REG_VALUE_TYPE::default();
            if RegQueryValueExW(
                hkey,
                PCWSTR(server_name.as_ptr()),
                None,
                Some(&mut srv_type),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut buf_bytes),
            ) == ERROR_SUCCESS
                && srv_type == REG_SZ
            {
                let len = (buf_bytes as usize / 2).min(buf.len());
                let raw = String::from_utf16_lossy(&buf[..len])
                    .trim_end_matches('\0')
                    .to_string();
                for segment in raw.split(';') {
                    let addr = segment
                        .split_once('=')
                        .map(|(_, v)| v)
                        .unwrap_or(segment)
                        .trim();
                    if let Some((_, port_str)) = addr.rsplit_once(':') {
                        if let Ok(port) = port_str.trim().parse::<u16>() {
                            if port > 0 {
                                ports.insert(port);
                            }
                        }
                    }
                }
            }
        }

        let _ = RegCloseKey(hkey);
    }
    ports
}

/// Detect local IP addresses bound to active VPN / TUN virtual network adapters.
fn detect_vpn_adapter_ips() -> HashSet<IpAddr> {
    let mut vpn_if_indices: HashSet<u32> = HashSet::new();
    let mut vpn_ips: HashSet<IpAddr> = HashSet::new();

    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr) != NO_ERROR || table_ptr.is_null() {
            return vpn_ips;
        }

        let table = &*table_ptr;
        let rows = std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);

        for row in rows {
            if row.OperStatus != IfOperStatusUp || row.Type == 24 {
                continue;
            }

            let desc = utf16_slice_to_lower(&row.Description);
            let alias = utf16_slice_to_lower(&row.Alias);
            let combined = format!("{} {}", desc, alias);

            if combined.contains("hyper-v")
                || combined.contains("vethernet")
                || combined.contains("wsl")
                || combined.contains("vmware")
                || combined.contains("virtualbox")
                || combined.contains("docker")
                || combined.contains("loopback")
            {
                continue;
            }

            let is_vpn_if = row.Type == 131
                || combined.contains("wintun")
                || combined.contains("wireguard")
                || combined.contains("openvpn")
                || combined.contains("tap-windows")
                || combined.contains("cloudflare")
                || combined.contains("warp")
                || combined.contains("tailscale")
                || combined.contains("zerotier")
                || combined.contains("sing-box")
                || combined.contains("clash")
                || combined.contains("mihomo")
                || combined.contains("hiddify")
                || combined.contains("nekobox")
                || combined.contains("nekoray")
                || combined.contains("v2ray")
                || combined.contains("proton")
                || combined.contains("mullvad")
                || combined.contains("windscribe")
                || combined.contains("expressvpn")
                || combined.contains("nordlynx")
                || combined.contains("anyconnect")
                || combined.contains("fortinet")
                || combined.contains("vpn");

            if is_vpn_if {
                vpn_if_indices.insert(row.InterfaceIndex);
            }
        }

        FreeMibTable(table_ptr as *const c_void);

        if vpn_if_indices.is_empty() {
            return vpn_ips;
        }

        let mut size: u32 = 0;
        let _ = GetIpAddrTable(None, &mut size, false);
        if size == 0 {
            return vpn_ips;
        }

        let mut buf = vec![0u8; size as usize];
        if GetIpAddrTable(Some(buf.as_mut_ptr() as *mut MIB_IPADDRTABLE), &mut size, false)
            == NO_ERROR.0
        {
            let ip_table = &*(buf.as_ptr() as *const MIB_IPADDRTABLE);
            let ip_rows = std::slice::from_raw_parts(
                ip_table.table.as_ptr(),
                ip_table.dwNumEntries as usize,
            );
            for ip_row in ip_rows {
                if vpn_if_indices.contains(&ip_row.dwIndex) {
                    let ip = Ipv4Addr::from(u32::from_be(ip_row.dwAddr));
                    if !ip.is_unspecified() && !ip.is_loopback() {
                        vpn_ips.insert(IpAddr::V4(ip));
                    }
                }
            }
        }
    }

    vpn_ips
}

/// Check if a process is a Windows OS service, driver daemon, WebView helper, VPN service, or KojaRaft itself
pub fn is_system_noise_process(name: &str, exe_path: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("kojaraft")
        || lower.starts_with("wiresock")
        || lower.starts_with("pid:")
    {
        return true;
    }

    if matches!(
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
            | "securityhealthsystray.exe"
            | "conhost.exe"
            | "compattelrunner.exe"
            | "textinputhost.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "applicationframehost.exe"
            | "lockapp.exe"
            | "searchapp.exe"
            | "searchindexer.exe"
            | "searchprotocolhost.exe"
            | "aggregatorhost.exe"
            | "msmpeng.exe"
            | "mpdefendercoreservice.exe"
            | "mpdefendercorereports.exe"
            | "nissrv.exe"
            | "msedgewebview2.exe"
            | "explorer.exe"
            | "taskmgr.exe"
            | "snippingtool.exe"
            | "screenclippinghost.exe"
            | "systemsettings.exe"
            | "dllhost.exe"
            | "backgroundtaskhost.exe"
            | "wmiprvse.exe"
            | "audiodg.exe"
            | "dashost.exe"
            | "ctfmon.exe"
            | "widgets.exe"
            | "widgetservice.exe"
            | "crossdeviceservice.exe"
            | "phoneexperiencehost.exe"
            | "usoclient.exe"
            | "wuauclt.exe"
            | "tiworker.exe"
            | "trustedinstaller.exe"
            | "mousocoreworker.exe"
            | "amdow.exe"
            | "amdrsserv.exe"
            | "atieclxx.exe"
            | "atiesrxx.exe"
            | "nvcontainer.exe"
            | "nvdisplay.container.exe"
            | "rtkauduservice64.exe"
            | "igfxcuiservice.exe"
    ) {
        return true;
    }

    if !exe_path.is_empty() {
        let path_lower = exe_path.to_ascii_lowercase().replace('/', "\\");
        if path_lower.contains("\\windows\\system32\\")
            || path_lower.contains("\\windows\\syswow64\\")
            || path_lower.contains("\\windows\\systemapps\\")
            || path_lower.contains("\\windows\\immersivecontrolpanel\\")
            || path_lower.contains("\\windows\\servicing\\")
            || path_lower.contains("\\windows\\winsxs\\")
            || path_lower.contains("\\microsoft\\edgewebview\\")
            || path_lower.contains("\\windows defender\\")
            || path_lower.contains("\\windowsapps\\microsoft.screensketch")
            || path_lower.contains("\\windowsapps\\microsoft.windowsnotepad")
            || path_lower.contains("\\windowsapps\\microsoft.windowscalculator")
            || path_lower.contains("\\windowsapps\\microsoftwindows.")
        {
            return true;
        }
    }

    false
}

#[derive(Default)]
struct ProcessScanResult {
    is_any_vpn_running: bool,
    is_wiresock_running: bool,
    running_names: HashSet<String>,
    pid_names: HashMap<u32, String>,
    vpn_pids: HashSet<u32>,
}

fn is_vpn_executable_name(lower: &str) -> bool {
    lower.contains("wiresock")
        || lower.contains("v2ray")
        || lower.contains("xray")
        || lower.contains("clash")
        || lower.contains("mihomo")
        || lower.contains("sing-box")
        || lower.contains("nekoray")
        || lower.contains("nekobox")
        || lower.contains("hiddify")
        || lower.contains("outline")
        || lower.contains("wireguard")
        || lower.contains("openvpn")
        || lower.contains("warp")
        || lower.contains("psiphon")
        || lower.contains("shadowsocks")
        || lower.contains("tun2socks")
        || lower.contains("tailscale")
        || lower.contains("protonvpn")
        || lower.contains("mullvad")
        || lower.contains("throne")
}

/// Scan running OS processes in a single Toolhelp32 snapshot syscall.
fn scan_running_processes() -> ProcessScanResult {
    let mut res = ProcessScanResult::default();

    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return res;
        };
        if snapshot.is_invalid() {
            return res;
        }

        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if !exe_name.is_empty() && pid > 4 {
                    let lower = exe_name.to_ascii_lowercase();
                    res.pid_names.insert(pid, exe_name);
                    res.running_names.insert(lower.clone());

                    if lower.contains("wiresock") {
                        res.is_wiresock_running = true;
                        res.is_any_vpn_running = true;
                        res.vpn_pids.insert(pid);
                    } else if is_vpn_executable_name(&lower) {
                        res.is_any_vpn_running = true;
                        res.vpn_pids.insert(pid);
                    }
                }

                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }

        let _ = CloseHandle(snapshot);
    }

    res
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

    let base_path =
        std::path::Path::new(r"C:\ProgramData\WireSock Foundation\WireSock Secure Connect");
    let xml_path = base_path.join("wiresock.config");

    let mut active_config = String::new();

    if let Ok(content) = std::fs::read_to_string(&xml_path) {
        if content.contains("<ConnectionStatus>") {
            rules.is_connected = content.contains("<ConnectionStatus>3</ConnectionStatus>");
        } else {
            rules.is_connected = true;
        }

        if let Some(start) = content.find("<ActiveConfig>") {
            if let Some(end) = content[start..].find("</ActiveConfig>") {
                active_config = content[start + "<ActiveConfig>".len()..start + end]
                    .trim()
                    .to_string();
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

fn is_known_proxy_port(port: u16) -> bool {
    matches!(
        port,
        1080 | 1081
            | 1082
            | 2080
            | 2081
            | 7890
            | 7891
            | 7892
            | 7893
            | 8118
            | 9090
            | 10800
            | 10808
            | 10809
            | 20170
            | 20171
            | 20172
    )
}

/// Infer whether an app without external TCP sockets (e.g. loopback-IPC or UDP-only apps
/// like Antigravity or TeamSpeak) routes via VPN based on active WireSock / VPN state.
fn infer_app_vpn_fallback(
    proc_name: &str,
    vpn_running: bool,
    wiresock_rules: &WireSockRules,
) -> Option<bool> {
    let lower_name = proc_name.to_ascii_lowercase();

    if wiresock_rules.is_connected {
        if is_app_matched(&lower_name, &wiresock_rules.disallowed_apps) {
            return Some(false);
        }
        if !wiresock_rules.allowed_apps.is_empty()
            && !is_app_matched(&lower_name, &wiresock_rules.allowed_apps)
        {
            return Some(false);
        }
        return Some(true);
    }

    if vpn_running
        && (lower_name.contains("antigravity")
            || lower_name.contains("language_server")
            || lower_name.contains("telegram")
            || lower_name.contains("discord"))
    {
        return Some(true);
    }

    None
}

/// Check if a socket endpoint is routed over VPN, TUN virtual adapter, or local proxy
pub fn is_vpn_or_proxy_endpoint(
    local_ip: IpAddr,
    remote_ip: IpAddr,
    port: u16,
    proc_name: &str,
    vpn_running: bool,
    wiresock_rules: &WireSockRules,
    vpn_adapter_ips: &HashSet<IpAddr>,
    vpn_proxy_listen_ports: &HashSet<u16>,
) -> bool {
    // 1. Loopback: classify as VPN when targeting a VPN/system proxy port, OR when an app
    //    talks locally under WireSock / known VPN helper IPC (e.g. Antigravity <-> language_server).
    if remote_ip.is_loopback() {
        if vpn_proxy_listen_ports.contains(&port) || (vpn_running && is_known_proxy_port(port)) {
            return true;
        }
        return infer_app_vpn_fallback(proc_name, vpn_running, wiresock_rules) == Some(true);
    }

    // 2. Socket bound to an active VPN/TUN virtual network adapter
    if vpn_adapter_ips.contains(&local_ip) {
        return true;
    }

    if let IpAddr::V4(v4) = remote_ip {
        let octets = v4.octets();

        // TUN fake-IP ranges: 198.18.0.0/15
        if octets[0] == 198 && (octets[1] == 18 || octets[1] == 19) {
            return true;
        }

        // Virtual adapter private subnets commonly configured by Clash/Sing-box TUN
        if vpn_running && octets[0] == 172 && octets[1] == 19 {
            return true;
        }

        // Tailscale / CGNAT VPN subnet: 100.64.0.0/10
        if octets[0] == 100 && (octets[1] >= 64 && octets[1] <= 127) {
            return true;
        }

        // Private LAN / Gateway proxy ports
        if v4.is_private() {
            return vpn_running && is_known_proxy_port(port);
        }

        if v4.is_unspecified() || v4.is_broadcast() {
            return false;
        }

        let lower_name = proc_name.to_ascii_lowercase();

        // WireSock WFP Split Tunneling
        if wiresock_rules.is_connected {
            if is_app_matched(&lower_name, &wiresock_rules.disallowed_apps) {
                return false;
            }
            if !wiresock_rules.allowed_apps.is_empty()
                && !is_app_matched(&lower_name, &wiresock_rules.allowed_apps)
            {
                return false;
            }
            return true;
        }

        if vpn_running
            && (lower_name.contains("telegram")
                || (octets[0] == 149 && octets[1] == 154)
                || (octets[0] == 91 && octets[1] == 108)
                || (octets[0] == 95 && octets[1] == 161 && octets[2] >= 192 && octets[2] <= 207))
        {
            return true;
        }

        if vpn_running
            && (lower_name.contains("discord")
                || lower_name.contains("twitter")
                || lower_name.contains("youtube")
                || lower_name.contains("antigravity"))
        {
            return true;
        }

        return false;
    }

    // IPv6 public traffic under WireSock
    if wiresock_rules.is_connected {
        let lower_name = proc_name.to_ascii_lowercase();
        if is_app_matched(&lower_name, &wiresock_rules.disallowed_apps) {
            return false;
        }
        if !wiresock_rules.allowed_apps.is_empty()
            && !is_app_matched(&lower_name, &wiresock_rules.allowed_apps)
        {
            return false;
        }
        return true;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_loopback_only_vpn_when_proxy_port_or_listener() {
        let mut vpn_ips = HashSet::new();
        vpn_ips.insert(IpAddr::V4(Ipv4Addr::new(10, 8, 0, 2)));
        let mut proxy_ports = HashSet::new();
        proxy_ports.insert(10808);
        let rules = WireSockRules::default();

        // Generic local dev server on 127.0.0.1:1420 should NOT be classified as VPN
        assert!(!is_vpn_or_proxy_endpoint(
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            1420,
            "node.exe",
            true,
            &rules,
            &vpn_ips,
            &proxy_ports,
        ));

        // Connection to active proxy listener 127.0.0.1:10808 IS VPN
        assert!(is_vpn_or_proxy_endpoint(
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            10808,
            "chrome.exe",
            false,
            &rules,
            &vpn_ips,
            &proxy_ports,
        ));

        // Antigravity loopback IPC while VPN is active classifies as VPN
        assert!(is_vpn_or_proxy_endpoint(
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
            54321,
            "Antigravity.exe",
            true,
            &rules,
            &vpn_ips,
            &proxy_ports,
        ));
    }

    #[test]
    fn test_tun_adapter_local_ip_marks_vpn() {
        let mut vpn_ips = HashSet::new();
        vpn_ips.insert(IpAddr::V4(Ipv4Addr::new(172, 16, 0, 2)));
        let proxy_ports = HashSet::new();
        let rules = WireSockRules::default();

        assert!(is_vpn_or_proxy_endpoint(
            IpAddr::V4(Ipv4Addr::new(172, 16, 0, 2)),
            IpAddr::V4(Ipv4Addr::new(142, 250, 185, 78)),
            443,
            "chrome.exe",
            true,
            &rules,
            &vpn_ips,
            &proxy_ports,
        ));

        assert!(!is_vpn_or_proxy_endpoint(
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)),
            IpAddr::V4(Ipv4Addr::new(142, 250, 185, 78)),
            443,
            "chrome.exe",
            true,
            &rules,
            &vpn_ips,
            &proxy_ports,
        ));
    }

    #[test]
    fn test_normalize_rate_clamps_and_scales() {
        assert_eq!(normalize_rate(0, 1.0), 0);
        assert_eq!(normalize_rate(1000, 1.0), 1000);
        assert_eq!(normalize_rate(2000, 2.0), 1000);
        assert_eq!(normalize_rate(1000, 0.01), 5000);
    }

    #[test]
    fn test_system_noise_filters_windows_and_daemons() {
        assert!(is_system_noise_process("svchost.exe", "C:\\Windows\\System32\\svchost.exe"));
        assert!(is_system_noise_process("msedgewebview2.exe", "C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application\\msedgewebview2.exe"));
        assert!(is_system_noise_process("MsMpEng.exe", "C:\\ProgramData\\Microsoft\\Windows Defender\\Platform\\MsMpEng.exe"));
        assert!(is_system_noise_process("wiresock-connect-service.exe", "C:\\Program Files\\WireSock\\wiresock-connect-service.exe"));
        assert!(is_system_noise_process("amdow.exe", "C:\\Program Files\\AMD\\CNext\\CNext\\amdow.exe"));
        assert!(is_system_noise_process("KojaRaft-v1.2.0.exe", "C:\\Users\\Amir\\Desktop\\Project\\KojaRaft\\KojaRaft-v1.2.0.exe"));

        assert!(!is_system_noise_process("Spotify.exe", "C:\\Users\\Amir\\AppData\\Roaming\\Spotify\\Spotify.exe"));
        assert!(!is_system_noise_process("ts3client_win64.exe", "C:\\Program Files\\TeamSpeak 3 Client\\ts3client_win64.exe"));
        assert!(!is_system_noise_process("Antigravity.exe", "C:\\Users\\Amir\\AppData\\Local\\Programs\\Antigravity\\Antigravity.exe"));
    }
}
