use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppAutoSyncRule {
    pub enabled: bool,
    pub target_list: String,
    #[serde(default)]
    pub timeout: Option<String>,
    #[serde(default)]
    pub cleanup_on_exit: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MikroTikConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub use_ssl: bool,
    pub username: String,
    pub password: String,
    pub wan_interface: String,
    #[serde(default)]
    pub vpn_address_lists: Vec<String>,
    #[serde(default)]
    pub direct_address_lists: Vec<String>,
    #[serde(default)]
    pub custom_address_lists: Vec<String>,
    #[serde(default = "default_target_list")]
    pub default_target_list: String,
    #[serde(default)]
    pub default_timeout: Option<String>,
    #[serde(default)]
    pub auto_sync_rules: HashMap<String, AppAutoSyncRule>,
}

fn default_target_list() -> String {
    "Bypass-VPN".to_string()
}

impl Default for MikroTikConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "192.168.88.1".to_string(),
            port: 80,
            use_ssl: false,
            username: "admin".to_string(),
            password: "".to_string(),
            wan_interface: "ether1".to_string(),
            vpn_address_lists: vec!["vpn_traffic".to_string(), "unblock_list".to_string()],
            direct_address_lists: vec!["iran_ips".to_string(), "bypass_list".to_string()],
            custom_address_lists: vec![
                "Bypass-VPN".to_string(),
                "Tunnel-VPN".to_string(),
                "Iran-Direct".to_string(),
                "Gaming-Proxy".to_string(),
            ],
            default_target_list: "Bypass-VPN".to_string(),
            default_timeout: Some("02:00:00".to_string()),
            auto_sync_rules: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MikroTikInfo {
    pub identity: String,
    pub version: String,
    pub board_name: String,
    pub interfaces: Vec<String>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MikroTikStatus {
    pub connected: bool,
    pub identity: Option<String>,
    pub version: Option<String>,
    pub board_name: Option<String>,
    pub interfaces: Vec<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LanDeviceStats {
    pub host_name: String,
    pub address: String,
    pub mac_address: String,
    pub status: String,
    pub comment: Option<String>,
    pub rate: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RouterStats {
    pub connected: bool,
    pub download_speed: u64, // bytes/sec
    pub upload_speed: u64,   // bytes/sec
    pub wan_interface: String,
    pub identity: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
}

impl Default for RouterStats {
    fn default() -> Self {
        Self {
            connected: false,
            download_speed: 0,
            upload_speed: 0,
            wan_interface: "".to_string(),
            identity: None,
            last_error: None,
        }
    }
}

/// Helper to parse numeric, float, or string values in JSON to u64
fn parse_json_u64(val: Option<&serde_json::Value>) -> u64 {
    match val {
        Some(serde_json::Value::Number(n)) => n
            .as_u64()
            .or_else(|| n.as_f64().map(|f| f.max(0.0).round() as u64))
            .unwrap_or(0),
        Some(serde_json::Value::String(s)) => {
            let trimmed = s.trim();
            trimmed
                .parse::<u64>()
                .or_else(|_| trimmed.parse::<f64>().map(|f| f.max(0.0).round() as u64))
                .unwrap_or(0)
        }
        _ => 0,
    }
}

/// Match standardized KojaRaft comments like `"Added by KojaRaft | firefox.exe"`
pub fn comment_matches_app(comment: &str, app_name: &str) -> bool {
    let c = comment.trim().to_ascii_lowercase();
    let app_lower = app_name.trim().to_ascii_lowercase();
    if app_lower.is_empty() {
        return false;
    }
    let app_stem = app_lower.strip_suffix(".exe").unwrap_or(&app_lower);
    let pattern_full = format!("added by kojaraft | {}", app_lower);
    let pattern_stem = format!("added by kojaraft | {}", app_stem);
    c == pattern_full || c == pattern_stem || c.contains(&pattern_full)
}

/// Strip `:port` from IPv4 endpoints (e.g. `149.154.167.91:443` -> `149.154.167.91`)
pub fn strip_port(ip_or_endpoint: &str) -> String {
    let trimmed = ip_or_endpoint.trim();
    if let Ok(sock) = trimmed.parse::<std::net::SocketAddr>() {
        return sock.ip().to_string();
    }
    if let Some((ip_part, _port_part)) = trimmed.split_once(':') {
        if ip_part.trim().parse::<Ipv4Addr>().is_ok() {
            return ip_part.trim().to_string();
        }
    }
    trimmed.to_string()
}

/// CIDR & IP fast matching structure
#[derive(Clone, Debug, Default)]
pub struct IpMatcher {
    exact_ips: HashSet<Ipv4Addr>,
    subnets: Vec<(u32, u32)>, // (network_address, netmask)
}

impl IpMatcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.exact_ips.clear();
        self.subnets.clear();
    }

    pub fn add(&mut self, entry: &str) {
        let entry = entry.trim();
        if entry.is_empty() {
            return;
        }

        if let Some((ip_str, mask_str)) = entry.split_once('/') {
            if let (Ok(ip), Ok(mask_len)) = (ip_str.trim().parse::<Ipv4Addr>(), mask_str.trim().parse::<u8>()) {
                if mask_len <= 32 {
                    let mask = if mask_len == 0 { 0 } else { !0u32 << (32 - mask_len) };
                    let net = u32::from(ip) & mask;
                    self.subnets.push((net, mask));
                }
            }
        } else if let Ok(ip) = entry.parse::<Ipv4Addr>() {
            self.exact_ips.insert(ip);
        }
    }

    pub fn matches(&self, ip: Ipv4Addr) -> bool {
        if self.exact_ips.contains(&ip) {
            return true;
        }
        let ip_u32 = u32::from(ip);
        for &(net, mask) in &self.subnets {
            if (ip_u32 & mask) == net {
                return true;
            }
        }
        false
    }
}

/// Standalone MikroTik REST Client
#[derive(Clone)]
pub struct MikroTikClient {
    config: MikroTikConfig,
    http: reqwest::blocking::Client,
}

impl MikroTikClient {
    pub fn build_http_client() -> Result<reqwest::blocking::Client, String> {
        Self::build_http_client_with_timeout(Duration::from_millis(2000))
    }

    pub fn build_cleanup_http_client() -> Result<reqwest::blocking::Client, String> {
        Self::build_http_client_with_timeout(Duration::from_millis(8000))
    }

    fn build_http_client_with_timeout(
        timeout: Duration,
    ) -> Result<reqwest::blocking::Client, String> {
        reqwest::blocking::Client::builder()
            .timeout(timeout)
            .danger_accept_invalid_certs(true)
            .build()
            .map_err(|e| format!("Failed to create HTTP client: {}", e))
    }

    pub fn new(config: MikroTikConfig) -> Result<Self, String> {
        let http = Self::build_http_client()?;
        Ok(Self { config, http })
    }

    pub fn new_cleanup(config: MikroTikConfig) -> Result<Self, String> {
        let http = Self::build_cleanup_http_client()?;
        Ok(Self { config, http })
    }

    pub fn with_http(config: MikroTikConfig, http: reqwest::blocking::Client) -> Self {
        Self { config, http }
    }

    fn base_url(&self) -> String {
        let scheme = if self.config.use_ssl { "https" } else { "http" };
        let mut host = self.config.host.trim();
        if let Some(stripped) = host
            .strip_prefix("https://")
            .or_else(|| host.strip_prefix("http://"))
        {
            host = stripped;
        }
        host = host.trim_end_matches('/');
        if host.contains(':') && !host.starts_with('[') {
            format!("{}://[{}]:{}", scheme, host, self.config.port)
        } else {
            format!("{}://{}:{}", scheme, host, self.config.port)
        }
    }

    fn auth_request(
        &self,
        rb: reqwest::blocking::RequestBuilder,
    ) -> reqwest::blocking::RequestBuilder {
        rb.basic_auth(&self.config.username, Some(&self.config.password))
    }

    /// Test connectivity and fetch identity, version, board name, and interfaces
    pub fn test_connection(&self) -> Result<MikroTikInfo, String> {
        let base = self.base_url();

        // 1. Identity
        let id_url = format!("{}/rest/system/identity", base);
        let id_resp = self
            .auth_request(self.http.get(&id_url))
            .send()
            .map_err(|e| format!("Connection error to {}: {}", id_url, e))?;

        if !id_resp.status().is_success() {
            return Err(format!(
                "HTTP auth failed or error (Status: {})",
                id_resp.status()
            ));
        }

        let id_val: serde_json::Value = id_resp
            .json()
            .map_err(|e| format!("Failed to parse identity JSON: {}", e))?;

        let identity = if let Some(arr) = id_val.as_array() {
            arr.first()
                .and_then(|v| v.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("MikroTik")
        } else {
            id_val
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("MikroTik")
        }
        .to_string();

        // 2. Resource info (version, board-name)
        let res_url = format!("{}/rest/system/resource", base);
        let mut version = "v7.x".to_string();
        let mut board_name = "RouterOS".to_string();

        if let Ok(res_resp) = self.auth_request(self.http.get(&res_url)).send() {
            if let Ok(res_val) = res_resp.json::<serde_json::Value>() {
                let target = if let Some(arr) = res_val.as_array() {
                    arr.first().cloned().unwrap_or(serde_json::Value::Null)
                } else {
                    res_val
                };

                if let Some(v) = target.get("version").and_then(|v| v.as_str()) {
                    version = v.to_string();
                }
                if let Some(b) = target.get("board-name").and_then(|v| v.as_str()) {
                    board_name = b.to_string();
                }
            }
        }

        // 3. Interfaces
        let interfaces = self.get_interfaces().unwrap_or_default();

        Ok(MikroTikInfo {
            identity,
            version,
            board_name,
            interfaces,
            model: None,
        })
    }

    /// Fetch list of all network interfaces
    pub fn get_interfaces(&self) -> Result<Vec<String>, String> {
        let if_url = format!("{}/rest/interface", self.base_url());
        let if_resp = self
            .auth_request(self.http.get(&if_url))
            .send()
            .map_err(|e| format!("Interface query failed: {}", e))?;

        if !if_resp.status().is_success() {
            return Err(format!("Interface query returned {}", if_resp.status()));
        }

        let val: serde_json::Value = if_resp
            .json()
            .map_err(|e| format!("Failed to parse interface JSON: {}", e))?;

        let mut list = Vec::new();
        if let Some(arr) = val.as_array() {
            for item in arr {
                if let Some(name) = item.get("name").and_then(|v| v.as_str()) {
                    list.push(name.to_string());
                }
            }
        }

        Ok(list)
    }

    /// Poll WAN traffic (returns (download_bytes_per_sec, upload_bytes_per_sec))
    pub fn poll_wan_traffic(&self) -> Result<(u64, u64), String> {
        let wan = self.config.wan_interface.trim();
        if wan.is_empty() {
            return Err("WAN interface not specified".to_string());
        }

        let base = self.base_url();
        let mon_url = format!("{}/rest/interface/monitor-traffic", base);

        // RouterOS v7 REST API: command flags like `once` expect `""` (empty string) in JSON body.
        // Only fall back on HTTP status errors (not network timeouts/connect failures, which would triple latency).
        let post_empty_once = self
            .auth_request(self.http.post(&mon_url))
            .json(&serde_json::json!({
                "interface": wan,
                "once": ""
            }))
            .send();

        let response = match post_empty_once {
            Ok(resp) if resp.status().is_success() => resp,
            Ok(_err_resp) => {
                // Fallback 1: some ROS builds accept boolean `true`
                let post_bool_once = self
                    .auth_request(self.http.post(&mon_url))
                    .json(&serde_json::json!({
                        "interface": wan,
                        "once": true
                    }))
                    .send();
                match post_bool_once {
                    Ok(resp) if resp.status().is_success() => resp,
                    Ok(_) => {
                        // Fallback 2: GET with query params
                        let encoded_wan = wan.replace(' ', "%20");
                        let get_url = format!(
                            "{}/rest/interface/monitor-traffic?interface={}&once=",
                            base, encoded_wan
                        );
                        self.auth_request(self.http.get(&get_url))
                            .send()
                            .map_err(|e| format!("Monitor traffic request failed: {}", e))?
                    }
                    Err(e) => return Err(format!("Monitor traffic request failed: {}", e)),
                }
            }
            Err(e) => return Err(format!("Monitor traffic request failed: {}", e)),
        };

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().unwrap_or_default();
            return Err(format!("Monitor traffic returned {}: {}", status, body));
        }

        let val: serde_json::Value = response
            .json()
            .map_err(|e| format!("Failed to parse monitor traffic JSON: {}", e))?;

        // Extract first array element or root object
        let item = if let Some(arr) = val.as_array() {
            arr.first().cloned().unwrap_or(serde_json::Value::Null)
        } else {
            val
        };

        let rx_bps = parse_json_u64(item.get("rx-bits-per-second"));
        let tx_bps = parse_json_u64(item.get("tx-bits-per-second"));

        // Convert bits/sec to bytes/sec; fallback to byte-per-second if bits field is absent/null
        let has_rx_bits = item.get("rx-bits-per-second").is_some_and(|v| !v.is_null());
        let rx_bytes = if has_rx_bits && (rx_bps > 0 || item.get("rx-byte-per-second").is_none()) {
            rx_bps / 8
        } else {
            parse_json_u64(item.get("rx-byte-per-second"))
        };

        let has_tx_bits = item.get("tx-bits-per-second").is_some_and(|v| !v.is_null());
        let tx_bytes = if has_tx_bits && (tx_bps > 0 || item.get("tx-byte-per-second").is_none()) {
            tx_bps / 8
        } else {
            parse_json_u64(item.get("tx-byte-per-second"))
        };

        // On the router WAN interface:
        // RX (received from ISP) = Download
        // TX (transmitted to ISP) = Upload
        Ok((rx_bytes, tx_bytes))
    }

    /// Fetch all firewall address-lists grouped by list name
    pub fn fetch_address_lists(&self) -> Result<HashMap<String, Vec<String>>, String> {
        let addr_url = format!("{}/rest/ip/firewall/address-list", self.base_url());
        let resp = self
            .auth_request(self.http.get(&addr_url))
            .send()
            .map_err(|e| format!("Fetch address list failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Address list request returned {}", resp.status()));
        }

        let val: serde_json::Value = resp
            .json()
            .map_err(|e| format!("Failed to parse address list JSON: {}", e))?;

        let mut result: HashMap<String, Vec<String>> = HashMap::new();

        if let Some(arr) = val.as_array() {
            for item in arr {
                let disabled = item
                    .get("disabled")
                    .and_then(|v| v.as_str())
                    .unwrap_or("false")
                    == "true";
                if disabled {
                    continue;
                }

                if let (Some(list), Some(addr)) = (
                    item.get("list").and_then(|v| v.as_str()),
                    item.get("address").and_then(|v| v.as_str()),
                ) {
                    result
                        .entry(list.to_string())
                        .or_default()
                        .push(addr.to_string());
                }
            }
        }

        Ok(result)
    }

    /// 1-click addition of an IP to a MikroTik address list (PUT /rest/ip/firewall/address-list)
    /// Automatically strips any `:port` suffix, attaches standardized comment: "Added by KojaRaft | <ApplicationName>",
    /// and supports optional native RouterOS timeout (e.g. "02:00:00" or "1d").
    pub fn add_to_address_list(
        &self,
        list_name: &str,
        ip: &str,
        app_or_comment: &str,
        timeout: Option<&str>,
    ) -> Result<(), String> {
        let bare_ip = strip_port(ip);
        if bare_ip.is_empty() {
            return Err("Empty IP address".to_string());
        }

        let addr_url = format!("{}/rest/ip/firewall/address-list", self.base_url());

        // Standardized comment formatting: "Added by KojaRaft | <ApplicationName>"
        let formatted_comment = if app_or_comment.starts_with("Added by KojaRaft | ") {
            app_or_comment.to_string()
        } else if !app_or_comment.trim().is_empty() {
            format!("Added by KojaRaft | {}", app_or_comment.trim())
        } else {
            "Added by KojaRaft".to_string()
        };

        let mut payload = serde_json::json!({
            "list": list_name.trim(),
            "address": bare_ip,
            "comment": formatted_comment
        });

        if let Some(t) = timeout {
            let t_trim = t.trim();
            if !t_trim.is_empty() {
                payload["timeout"] = serde_json::Value::String(t_trim.to_string());
            }
        }

        let resp = self
            .auth_request(self.http.put(&addr_url))
            .json(&payload)
            .send()
            .map_err(|e| format!("Failed to add IP to address list: {}", e))?;

        if resp.status().is_success() {
            Ok(())
        } else {
            let status = resp.status();
            let body = resp.text().unwrap_or_default();
            // RouterOS returns 400 "failure: already have such entry" if IP is already in that list
            if body.to_ascii_lowercase().contains("already have such entry") {
                return Ok(());
            }
            Err(format!("RouterOS error {}: {}", status, body))
        }
    }

    /// Remove a specific IP from address list (optionally restricted to a specific list_name)
    pub fn remove_from_address_list(&self, list_name: Option<&str>, ip: &str) -> Result<usize, String> {
        let bare_ip = strip_port(ip);
        let addr_url = format!("{}/rest/ip/firewall/address-list", self.base_url());
        let resp = self
            .auth_request(self.http.get(&addr_url))
            .send()
            .map_err(|e| format!("Address list query failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Query returned {}", resp.status()));
        }

        let val: serde_json::Value = resp
            .json()
            .map_err(|e| format!("Failed to parse address list JSON: {}", e))?;

        let mut count = 0;
        if let Some(arr) = val.as_array() {
            for item in arr {
                let item_addr = item
                    .get("address")
                    .and_then(|v| v.as_str())
                    .map(strip_port)
                    .unwrap_or_default();
                let item_list = item.get("list").and_then(|v| v.as_str()).unwrap_or("");
                let item_id = item.get(".id").or_else(|| item.get("id")).and_then(|v| v.as_str());

                if item_addr == bare_ip {
                    if let Some(ln) = list_name {
                        if !item_list.eq_ignore_ascii_case(ln.trim()) {
                            continue;
                        }
                    }
                    if let Some(id) = item_id {
                        let del_url = format!("{}/rest/ip/firewall/address-list/{}", self.base_url(), id.trim());
                        match self.auth_request(self.http.delete(&del_url)).send() {
                            Ok(del_resp) if del_resp.status().is_success() => {
                                count += 1;
                            }
                            Ok(del_resp) => {
                                eprintln!(
                                    "[KojaRaft MikroTik] Failed to delete entry {}: status {}",
                                    id,
                                    del_resp.status()
                                );
                            }
                            Err(e) => {
                                eprintln!("[KojaRaft MikroTik] Delete request error for {}: {}", id, e);
                            }
                        }
                    }
                }
            }
        }

        Ok(count)
    }

    /// On-App-Exit / Manual Auto Cleanup:
    /// Queries GET /rest/ip/firewall/address-list (filtered by `?list=` when target_list is provided,
    /// with unfiltered fallback), matches `comment` == "Added by KojaRaft | <app_name>" (case-insensitive),
    /// and deletes each matching entry by `.id`.
    pub fn cleanup_app_entries(
        &self,
        app_name: &str,
        target_list: Option<&str>,
    ) -> Result<usize, String> {
        let base_addr_url = format!("{}/rest/ip/firewall/address-list", self.base_url());
        let resp = if let Some(tl) = target_list.map(str::trim).filter(|s| !s.is_empty()) {
            let encoded_list = tl.replace(' ', "%20");
            let filtered_url = format!("{}?list={}", base_addr_url, encoded_list);
            match self.auth_request(self.http.get(&filtered_url)).send() {
                Ok(r) if r.status().is_success() => r,
                _ => self
                    .auth_request(self.http.get(&base_addr_url))
                    .send()
                    .map_err(|e| format!("Address list query failed: {}", e))?,
            }
        } else {
            self.auth_request(self.http.get(&base_addr_url))
                .send()
                .map_err(|e| format!("Address list query failed: {}", e))?
        };

        if !resp.status().is_success() {
            return Err(format!("Query returned {}", resp.status()));
        }

        let val: serde_json::Value = resp
            .json()
            .map_err(|e| format!("Failed to parse address list JSON: {}", e))?;

        let mut count = 0;
        if let Some(arr) = val.as_array() {
            for item in arr {
                let comment = item
                    .get("comment")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let item_list = item.get("list").and_then(|v| v.as_str()).unwrap_or("");
                let item_id = item.get(".id").or_else(|| item.get("id")).and_then(|v| v.as_str());

                if !comment_matches_app(comment, app_name) {
                    continue;
                }

                if let Some(tl) = target_list.map(str::trim).filter(|s| !s.is_empty()) {
                    if !item_list.eq_ignore_ascii_case(tl) {
                        continue;
                    }
                }

                if let Some(id) = item_id {
                    let del_url = format!("{}/rest/ip/firewall/address-list/{}", self.base_url(), id.trim());
                    match self.auth_request(self.http.delete(&del_url)).send() {
                        Ok(del_resp) if del_resp.status().is_success() => {
                            count += 1;
                        }
                        Ok(del_resp) => {
                            eprintln!(
                                "[KojaRaft MikroTik] Cleanup delete {} failed: status {}",
                                id,
                                del_resp.status()
                            );
                        }
                        Err(e) => {
                            eprintln!("[KojaRaft MikroTik] Cleanup delete {} error: {}", id, e);
                        }
                    }
                }
            }
        }

        Ok(count)
    }

    /// Get active LAN DHCP leases
    pub fn get_lan_devices(&self) -> Result<Vec<LanDeviceStats>, String> {
        let lease_url = format!("{}/rest/ip/dhcp-server/lease", self.base_url());
        let resp = self
            .auth_request(self.http.get(&lease_url))
            .send()
            .map_err(|e| format!("Failed to fetch DHCP leases: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("DHCP lease query returned {}", resp.status()));
        }

        let val: serde_json::Value = resp
            .json()
            .map_err(|e| format!("Failed to parse DHCP lease JSON: {}", e))?;

        let mut devices = Vec::new();
        if let Some(arr) = val.as_array() {
            for item in arr {
                let address = item
                    .get("address")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let mac = item
                    .get("mac-address")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let host_name = item
                    .get("host-name")
                    .or_else(|| item.get("active-hostname"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown")
                    .to_string();
                let status = item
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("bound")
                    .to_string();
                let comment = item
                    .get("comment")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let rate = item
                    .get("rate")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());

                if !address.is_empty() {
                    devices.push(LanDeviceStats {
                        host_name,
                        address,
                        mac_address: mac,
                        status,
                        comment,
                        rate,
                    });
                }
            }
        }

        Ok(devices)
    }
}

/// Disk persistence helpers for MikroTikConfig in %APPDATA%\KojaRaft\mikrotik_config.json
pub fn get_config_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("KojaRaft");
        let _ = std::fs::create_dir_all(&dir);
        dir.join("mikrotik_config.json")
    } else {
        PathBuf::from("mikrotik_config.json")
    }
}

pub fn load_config_from_disk() -> MikroTikConfig {
    let path = get_config_path();
    if path.exists() {
        if let Ok(content) = std::fs::read_to_string(path) {
            if let Ok(cfg) = serde_json::from_str::<MikroTikConfig>(&content) {
                return cfg;
            }
        }
    }
    MikroTikConfig::default()
}

pub fn save_config_to_disk(cfg: &MikroTikConfig) -> Result<(), String> {
    let path = get_config_path();
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| format!("Failed to write config: {}", e))
}

/// Re-sync interval for cached synced IPs so RouterOS TTL expirations get refreshed for long-lived apps
const SYNCED_IP_REFRESH_INTERVAL: Duration = Duration::from_secs(1800);
const MAX_CONCURRENT_SYNC_WORKERS: usize = 6;

/// Global MikroTik Manager that performs non-blocking background polling & caching
pub struct MikroTikManager {
    config: Arc<RwLock<MikroTikConfig>>,
    cached_stats: Arc<RwLock<RouterStats>>,
    vpn_matcher: Arc<RwLock<IpMatcher>>,
    direct_matcher: Arc<RwLock<IpMatcher>>,
    router_identity: Arc<RwLock<Option<String>>>,
    synced_ips: Arc<RwLock<HashMap<(String, String), Instant>>>,
    in_flight_ips: Arc<Mutex<HashMap<(String, String), Instant>>>,
    active_sync_workers: Arc<AtomicUsize>,
    http_client: reqwest::blocking::Client,
    force_refresh_lists: Arc<std::sync::atomic::AtomicBool>,
}

impl MikroTikManager {
    pub fn new() -> Arc<Self> {
        let initial_config = load_config_from_disk();
        let config = Arc::new(RwLock::new(initial_config));
        let cached_stats = Arc::new(RwLock::new(RouterStats::default()));
        let vpn_matcher = Arc::new(RwLock::new(IpMatcher::new()));
        let direct_matcher = Arc::new(RwLock::new(IpMatcher::new()));
        let router_identity = Arc::new(RwLock::new(None));
        let synced_ips = Arc::new(RwLock::new(HashMap::new()));
        let in_flight_ips = Arc::new(Mutex::new(HashMap::new()));
        let active_sync_workers = Arc::new(AtomicUsize::new(0));
        let force_refresh_lists = Arc::new(std::sync::atomic::AtomicBool::new(true));

        let http_client = MikroTikClient::build_http_client().unwrap_or_else(|_| {
            reqwest::blocking::Client::new()
        });

        let mgr = Arc::new(Self {
            config: Arc::clone(&config),
            cached_stats: Arc::clone(&cached_stats),
            vpn_matcher: Arc::clone(&vpn_matcher),
            direct_matcher: Arc::clone(&direct_matcher),
            router_identity: Arc::clone(&router_identity),
            synced_ips: Arc::clone(&synced_ips),
            in_flight_ips: Arc::clone(&in_flight_ips),
            active_sync_workers: Arc::clone(&active_sync_workers),
            http_client: http_client.clone(),
            force_refresh_lists: Arc::clone(&force_refresh_lists),
        });

        // Spawn dedicated background thread for non-blocking MikroTik polling
        let thread_config = Arc::clone(&config);
        let thread_stats = Arc::clone(&cached_stats);
        let thread_vpn = Arc::clone(&vpn_matcher);
        let thread_direct = Arc::clone(&direct_matcher);
        let thread_identity = Arc::clone(&router_identity);
        let thread_http = http_client;
        let thread_force_refresh = Arc::clone(&force_refresh_lists);

        std::thread::spawn(move || {
            let mut last_address_list_refresh = Instant::now() - Duration::from_secs(3600);

            loop {
                std::thread::sleep(Duration::from_millis(1000));

                let cfg = thread_config.read().clone();
                if !cfg.enabled || cfg.host.trim().is_empty() {
                    let mut s = thread_stats.write();
                    s.connected = false;
                    s.download_speed = 0;
                    s.upload_speed = 0;
                    s.last_error = None;
                    continue;
                }

                let client = MikroTikClient::with_http(cfg.clone(), thread_http.clone());

                // 1. Fetch Identity if not yet cached
                if thread_identity.read().is_none() {
                    match client.test_connection() {
                        Ok(info) => {
                            *thread_identity.write() = Some(info.identity);
                        }
                        Err(e) => {
                            eprintln!("[KojaRaft MikroTik] Identity check failed: {}", e);
                        }
                    }
                }

                // 2. Poll WAN Traffic
                match client.poll_wan_traffic() {
                    Ok((down, up)) => {
                        let id = thread_identity.read().clone();
                        let mut s = thread_stats.write();
                        s.connected = true;
                        s.download_speed = down;
                        s.upload_speed = up;
                        s.wan_interface = cfg.wan_interface.clone();
                        s.identity = id;
                        s.last_error = None;
                    }
                    Err(e) => {
                        let mut s = thread_stats.write();
                        s.connected = false;
                        s.download_speed = 0;
                        s.upload_speed = 0;
                        s.last_error = Some(e);
                    }
                }

                // 3. Periodically refresh Address Lists (every 10s or on config change)
                let should_refresh = thread_force_refresh.swap(false, std::sync::atomic::Ordering::SeqCst)
                    || last_address_list_refresh.elapsed() >= Duration::from_secs(10);

                if should_refresh {
                    if let Ok(lists) = client.fetch_address_lists() {
                        let mut new_vpn = IpMatcher::new();
                        let mut new_direct = IpMatcher::new();

                        for (list_name, entries) in &lists {
                            let lower = list_name.to_lowercase();
                            let is_vpn = cfg
                                .vpn_address_lists
                                .iter()
                                .any(|v| v.eq_ignore_ascii_case(list_name))
                                || lower.contains("vpn")
                                || lower.contains("tunnel")
                                || lower.contains("proxy");

                            let is_dir = cfg
                                .direct_address_lists
                                .iter()
                                .any(|d| d.eq_ignore_ascii_case(list_name))
                                || lower.contains("direct")
                                || lower.contains("bypass")
                                || lower.contains("iran");

                            if is_vpn {
                                for entry in entries {
                                    new_vpn.add(entry);
                                }
                            }
                            if is_dir {
                                for entry in entries {
                                    new_direct.add(entry);
                                }
                            }
                        }

                        *thread_vpn.write() = new_vpn;
                        *thread_direct.write() = new_direct;
                        last_address_list_refresh = Instant::now();
                    }
                }
            }
        });

        mgr
    }

    pub fn get_config(&self) -> MikroTikConfig {
        self.config.read().clone()
    }

    /// Save settings from MikroTikModal while preserving live per-app auto_sync_rules
    /// so modal edits never clobber rules toggled in ProcessRow.
    pub fn set_config(&self, mut new_cfg: MikroTikConfig) -> Result<(), String> {
        {
            let mut cfg = self.config.write();
            new_cfg.auto_sync_rules = cfg.auto_sync_rules.clone();
            save_config_to_disk(&new_cfg)?;
            *cfg = new_cfg;
        }
        *self.router_identity.write() = None; // Reset cached identity to re-fetch
        self.force_refresh_lists.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    pub fn get_stats(&self) -> RouterStats {
        self.cached_stats.read().clone()
    }

    pub fn is_enabled(&self) -> bool {
        self.config.read().enabled
    }

    pub fn check_route(&self, ip: Ipv4Addr) -> Option<crate::network_monitor::RouteType> {
        if !self.is_enabled() {
            return None;
        }

        if self.vpn_matcher.read().matches(ip) {
            return Some(crate::network_monitor::RouteType::MT_VPN);
        }

        if self.direct_matcher.read().matches(ip) {
            return Some(crate::network_monitor::RouteType::MT_DIR);
        }

        None
    }

    /// Forget a specific IP from the synced cache (e.g. after manual removal)
    pub fn forget_synced_ip(&self, ip: &str) {
        let bare = strip_port(ip);
        self.synced_ips.write().retain(|(_, cached_ip), _| cached_ip != &bare);
        self.in_flight_ips.lock().retain(|(_, cached_ip), _| cached_ip != &bare);
    }

    /// Forget all cached IPs for a given app (e.g. after manual purge)
    pub fn forget_synced_app(&self, app_name: &str) {
        let app_lower = app_name.trim().to_ascii_lowercase();
        self.synced_ips.write().retain(|(app, _), _| app != &app_lower);
        self.in_flight_ips.lock().retain(|(app, _), _| app != &app_lower);
    }

    /// Auto-sync engine: Check if this app has an auto-sync rule. If so, add new remote IP to MikroTik.
    /// Only caches `(app_name, ip)` AFTER RouterOS confirms success (`2xx` or `already have such entry`).
    pub fn handle_socket_seen(&self, app_name: &str, remote_ip: Ipv4Addr) {
        if remote_ip.is_unspecified()
            || remote_ip.is_loopback()
            || remote_ip.is_broadcast()
            || remote_ip.is_private()
            || remote_ip.is_link_local()
            || remote_ip.is_multicast()
        {
            return;
        }

        if !self.is_enabled() {
            return;
        }

        let app_lower = app_name.to_ascii_lowercase();
        let ip_str = remote_ip.to_string();

        let cfg = self.config.read().clone();
        if let Some(rule) = cfg.auto_sync_rules.get(&app_lower) {
            if rule.enabled && !rule.target_list.trim().is_empty() {
                let key = (app_lower.clone(), ip_str.clone());

                if let Some(synced_at) = self.synced_ips.read().get(&key) {
                    if synced_at.elapsed() < SYNCED_IP_REFRESH_INTERVAL {
                        return;
                    }
                }

                // Cap concurrent background sync threads so connection bursts cannot trigger thread storms
                if self.active_sync_workers.load(Ordering::Relaxed) >= MAX_CONCURRENT_SYNC_WORKERS {
                    return;
                }

                // Deduplicate in-flight requests and enforce a 5-second retry cooldown after failures
                {
                    let mut in_flight = self.in_flight_ips.lock();
                    in_flight.retain(|_, ts| ts.elapsed() < Duration::from_secs(60));
                    if let Some(last_attempt) = in_flight.get(&key) {
                        if last_attempt.elapsed() < Duration::from_secs(5) {
                            return;
                        }
                    }
                    in_flight.insert(key.clone(), Instant::now());
                }

                self.active_sync_workers.fetch_add(1, Ordering::Relaxed);
                let target_list = rule.target_list.clone();
                let timeout = rule.timeout.clone();
                let app_name_owned = app_name.to_string();
                let synced_clone = Arc::clone(&self.synced_ips);
                let in_flight_clone = Arc::clone(&self.in_flight_ips);
                let workers_clone = Arc::clone(&self.active_sync_workers);
                let http_clone = self.http_client.clone();

                std::thread::spawn(move || {
                    let client = MikroTikClient::with_http(cfg, http_clone);
                    match client.add_to_address_list(
                        &target_list,
                        &ip_str,
                        &app_name_owned,
                        timeout.as_deref(),
                    ) {
                        Ok(()) => {
                            synced_clone.write().insert(key.clone(), Instant::now());
                            in_flight_clone.lock().remove(&key);
                        }
                        Err(e) => {
                            eprintln!(
                                "[KojaRaft MikroTik] Auto-sync failed for {} ({} -> {}): {}",
                                app_name_owned, ip_str, target_list, e
                            );
                            // Keep timestamp updated in in_flight_ips so it waits 5s before retrying,
                            // and do NOT add to synced_ips so it retries cleanly.
                            in_flight_clone.lock().insert(key, Instant::now());
                        }
                    }
                    workers_clone.fetch_sub(1, Ordering::Relaxed);
                });
            }
        }
    }

    /// On-App-Exit Auto Cleanup: When an app closes completely (after grace period),
    /// delete its entries from the target list and clear the synced cache so reopening re-syncs.
    pub fn handle_app_inactive(&self, app_name: &str) {
        if !self.is_enabled() {
            return;
        }

        let app_lower = app_name.to_ascii_lowercase();
        let cfg = self.config.read().clone();
        if let Some(rule) = cfg.auto_sync_rules.get(&app_lower) {
            if rule.enabled && rule.cleanup_on_exit {
                let app_name_owned = app_name.to_string();
                let target_list = rule.target_list.clone();
                let synced_ips_clone = Arc::clone(&self.synced_ips);
                let in_flight_clone = Arc::clone(&self.in_flight_ips);
                let http_clone = MikroTikClient::build_cleanup_http_client()
                    .unwrap_or_else(|_| self.http_client.clone());

                std::thread::spawn(move || {
                    let client = MikroTikClient::with_http(cfg, http_clone);
                    match client.cleanup_app_entries(&app_name_owned, Some(&target_list)) {
                        Ok(deleted) => {
                            if deleted > 0 {
                                eprintln!(
                                    "[KojaRaft MikroTik] Auto-cleanup removed {} entries for {} from {}",
                                    deleted, app_name_owned, target_list
                                );
                            }
                            synced_ips_clone.write().retain(|(app, _), _| app != &app_lower);
                            in_flight_clone.lock().retain(|(app, _), _| app != &app_lower);
                        }
                        Err(e) => {
                            eprintln!(
                                "[KojaRaft MikroTik] Auto-cleanup failed for {}: {}",
                                app_name_owned, e
                            );
                        }
                    }
                });
            }
        }
    }

    /// Clean up all rules with `cleanup_on_exit` enabled when KojaRaft itself shuts down.
    pub fn cleanup_all_exit_rules(&self) {
        let cfg = self.config.read().clone();
        if !cfg.enabled || cfg.host.trim().is_empty() {
            return;
        }

        let targets: Vec<(String, String)> = cfg
            .auto_sync_rules
            .iter()
            .filter(|(_, rule)| rule.enabled && rule.cleanup_on_exit && !rule.target_list.trim().is_empty())
            .map(|(app, rule)| (app.clone(), rule.target_list.clone()))
            .collect();

        if targets.is_empty() {
            return;
        }

        let http = MikroTikClient::build_cleanup_http_client()
            .unwrap_or_else(|_| self.http_client.clone());
        let client = MikroTikClient::with_http(cfg, http);

        for (app_name, target_list) in targets {
            let _ = client.cleanup_app_entries(&app_name, Some(&target_list));
            self.synced_ips.write().retain(|(app, _), _| app != &app_name);
            self.in_flight_ips.lock().retain(|(app, _), _| app != &app_name);
        }
    }

    pub fn set_app_rule(&self, app_name: String, rule: AppAutoSyncRule) -> Result<(), String> {
        let app_lower = app_name.to_ascii_lowercase();
        {
            let mut cfg = self.config.write();
            let prev_target = cfg
                .auto_sync_rules
                .get(&app_lower)
                .map(|r| r.target_list.clone());
            // If target list changed or rule disabled/enabled, clear cached synced IPs for this app
            if prev_target.as_deref() != Some(rule.target_list.as_str()) || !rule.enabled {
                self.synced_ips.write().retain(|(app, _), _| app != &app_lower);
                self.in_flight_ips.lock().retain(|(app, _), _| app != &app_lower);
            }
            cfg.auto_sync_rules.insert(app_lower, rule);
            save_config_to_disk(&cfg)?;
        }
        Ok(())
    }

    pub fn get_app_rules(&self) -> HashMap<String, AppAutoSyncRule> {
        self.config.read().auto_sync_rules.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_base_url_sanitizes_host_and_ipv6() {
        let mut cfg = MikroTikConfig::default();
        cfg.host = "  http://192.168.88.1/  ".to_string();
        cfg.port = 8080;
        let client = MikroTikClient::new(cfg.clone()).unwrap();
        assert_eq!(client.base_url(), "http://192.168.88.1:8080");

        cfg.use_ssl = true;
        cfg.host = "fd00::1".to_string();
        cfg.port = 443;
        let client_v6 = MikroTikClient::new(cfg).unwrap();
        assert_eq!(client_v6.base_url(), "https://[fd00::1]:443");
    }

    #[test]
    fn test_ip_matcher_exact_and_cidr() {
        let mut matcher = IpMatcher::new();
        matcher.add("149.154.167.91");
        matcher.add("198.18.0.0/15");
        assert!(matcher.matches(Ipv4Addr::new(149, 154, 167, 91)));
        assert!(matcher.matches(Ipv4Addr::new(198, 19, 12, 34)));
        assert!(!matcher.matches(Ipv4Addr::new(8, 8, 8, 8)));
    }

    #[test]
    fn test_comment_matches_app_handles_exe_and_case() {
        assert!(comment_matches_app("Added by KojaRaft | Firefox.exe", "firefox.exe"));
        assert!(comment_matches_app("Added by KojaRaft | firefox", "firefox.exe"));
        assert!(!comment_matches_app("Added by KojaRaft | other.exe", "firefox.exe"));
    }
}
