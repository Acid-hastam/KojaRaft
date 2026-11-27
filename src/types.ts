export type RouteType = 'VPN' | 'DIRECT' | 'HYBRID' | 'IDLE' | 'MT_VPN' | 'MT_DIR';

export interface SocketEndpointSummary {
  local: string;
  remote: string;
  protocol: string;
  is_vpn: boolean;
  state: string;
  download_speed: number;
  upload_speed: number;
  total_bytes: number;
  is_estimated?: boolean;
}

export interface ProcessNetworkStats {
  pid: number;
  name: string;
  exe_path: string;
  icon_base64: string | null;
  memory_bytes: number;
  download_speed: number;
  upload_speed: number;
  session_download: number;
  session_upload: number;
  route_type: RouteType;
  active_sockets: number;
  is_system_noise: boolean;
  top_endpoints: SocketEndpointSummary[];
}

export interface RouterStats {
  connected: boolean;
  download_speed: number;
  upload_speed: number;
  wan_interface: string;
  identity?: string;
  last_error?: string | null;
}

export interface AppAutoSyncRule {
  enabled: boolean;
  target_list: string;
  timeout?: string | null;
  cleanup_on_exit?: boolean;
}

export interface MikroTikConfig {
  enabled: boolean;
  host: string;
  port: number;
  use_ssl: boolean;
  username: string;
  password: string;
  wan_interface: string;
  vpn_address_lists: string[];
  direct_address_lists: string[];
  custom_address_lists: string[];
  default_target_list: string;
  default_timeout?: string | null;
  auto_sync_rules?: Record<string, AppAutoSyncRule>;
}

export interface MikroTikStatus {
  connected: boolean;
  identity?: string | null;
  version?: string | null;
  board_name?: string | null;
  interfaces: string[];
  error?: string | null;
}

export interface LanDeviceStats {
  host_name: string;
  address: string;
  mac_address: string;
  status: string;
  comment?: string | null;
  rate?: string | null;
}

export interface NetworkUpdatePayload {
  timestamp: number;
  global_download_speed: number;
  global_upload_speed: number;
  global_session_download: number;
  global_session_upload: number;
  is_elevated: boolean;
  active_connections_count: number;
  active_processes_count: number;
  processes: ProcessNetworkStats[];
  router_stats?: RouterStats;
}

export interface IpApiData {
  query?: string;
  status?: string;
  message?: string;
  continent?: string;
  continentCode?: string;
  country?: string;
  countryCode?: string;
  region?: string;
  regionName?: string;
  city?: string;
  district?: string;
  zip?: string;
  lat?: number;
  lon?: number;
  timezone?: string;
  offset?: number;
  currency?: string;
  isp?: string;
  org?: string;
  as?: string;
  asname?: string;
  reverse?: string;
  mobile?: boolean;
  proxy?: boolean;
  hosting?: boolean;
}

export interface IpApiDnsData {
  dns?: {
    geo?: string;
    ip?: string;
  };
}

export interface IpApiLookupPayload {
  ip_info: IpApiData;
  dns_info?: IpApiDnsData | null;
  dns_error?: string | null;
}
