export type RouteType = 'VPN' | 'DIRECT' | 'HYBRID' | 'IDLE';

export interface SocketEndpointSummary {
  local: string;
  remote: string;
  protocol: string;
  is_vpn: boolean;
  state: string;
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
}
