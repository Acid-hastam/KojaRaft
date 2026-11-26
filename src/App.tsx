import { useState, useEffect, useMemo, useCallback } from 'react';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { TitleBar } from './components/TitleBar';
import { SpeedTicker } from './components/SpeedTicker';
import { ProcessRow } from './components/ProcessRow';
import { RadarIdle } from './components/RadarIdle';
import { MikroTikModal } from './components/MikroTikModal';
import { NetworkUpdatePayload, ProcessNetworkStats, MikroTikConfig } from './types';
import { Search, Eye, EyeOff, Sparkles, ExternalLink, RefreshCw } from 'lucide-react';
import {
  fetchLatestRelease,
  openExternalUrl,
  CURRENT_VERSION,
  UpdateInfo,
} from './utils/updater';

export default function App() {
  const [networkData, setNetworkData] = useState<NetworkUpdatePayload>({
    timestamp: 0,
    global_download_speed: 0,
    global_upload_speed: 0,
    global_session_download: 0,
    global_session_upload: 0,
    is_elevated: false,
    active_connections_count: 0,
    active_processes_count: 0,
    processes: [],
  });

  const [searchQuery, setSearchQuery] = useState('');
  const [routeFilter, setRouteFilter] = useState<'ALL' | 'VPN' | 'DIRECT'>('ALL');
  const [showInactive, setShowInactive] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [sortBy, setSortBy] = useState<'DATA' | 'SPEED' | 'NAME'>('DATA');
  const [expandedApps, setExpandedApps] = useState<Set<string>>(new Set());

  // Update checking state
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateStatusText, setUpdateStatusText] = useState<string | null>(null);
  const [isUpdateBannerDismissed, setIsUpdateBannerDismissed] = useState(false);

  // MikroTik modal & config state
  const [isMikroTikModalOpen, setIsMikroTikModalOpen] = useState(false);
  const [mikrotikConfig, setMikrotikConfig] = useState<MikroTikConfig | null>(null);

  const loadMikroTikConfig = useCallback(() => {
    invoke<MikroTikConfig>('get_mikrotik_config')
      .then((cfg) => {
        if (cfg) setMikrotikConfig(cfg);
      })
      .catch((err) => console.warn('Failed to load MikroTik config:', err));
  }, []);

  useEffect(() => {
    loadMikroTikConfig();
  }, [loadMikroTikConfig]);

  const mikrotikStatus: 'connected' | 'degraded' | 'disabled' = useMemo(() => {
    if (!mikrotikConfig?.enabled) return 'disabled';
    if (networkData.router_stats?.connected) return 'connected';
    return 'degraded';
  }, [mikrotikConfig?.enabled, networkData.router_stats?.connected]);

  // Prevent right-click default browser menu (Print, Reload, Inspect, etc.)
  useEffect(() => {
    const handleContextMenu = (e: MouseEvent) => {
      e.preventDefault();
    };
    window.addEventListener('contextmenu', handleContextMenu);
    return () => window.removeEventListener('contextmenu', handleContextMenu);
  }, []);

  // Toggle expanded state for an app
  const toggleExpand = useCallback((appName: string) => {
    setExpandedApps((prev) => {
      const next = new Set(prev);
      if (next.has(appName)) {
        next.delete(appName);
      } else {
        next.add(appName);
      }
      return next;
    });
  }, []);

  // Check GitHub releases for updates
  const checkUpdates = useCallback(async (isManual = false) => {
    try {
      if (isManual) setCheckingUpdate(true);
      const info = await fetchLatestRelease();
      setUpdateInfo(info);
      if (info.hasUpdate) {
        setIsUpdateBannerDismissed(false);
        if (isManual) {
          setUpdateStatusText(`v${info.latestVersion} available!`);
        }
      } else {
        if (isManual) {
          setUpdateStatusText(`✓ Up to date (v${CURRENT_VERSION})`);
          setTimeout(() => setUpdateStatusText(null), 3500);
        }
      }
    } catch (err) {
      console.warn('Check update error:', err);
      if (isManual) {
        setUpdateStatusText('Check failed');
        setTimeout(() => setUpdateStatusText(null), 3000);
      }
    } finally {
      if (isManual) setCheckingUpdate(false);
    }
  }, []);

  // Background check on app launch
  useEffect(() => {
    const timer = setTimeout(() => {
      checkUpdates(false);
    }, 1500);
    return () => clearTimeout(timer);
  }, [checkUpdates]);

  // Listen for update check triggered from System Tray
  useEffect(() => {
    const unlistenPromise = listen('check-for-updates', () => {
      checkUpdates(true);
    });
    return () => {
      unlistenPromise.then((unlisten) => unlisten());
    };
  }, [checkUpdates]);

  const handleOpenUpdate = useCallback(() => {
    if (updateInfo) {
      openExternalUrl(updateInfo.downloadUrl || updateInfo.releaseUrl);
    }
  }, [updateInfo]);

  // Subscribe to real-time telemetry events
  useEffect(() => {
    invoke<NetworkUpdatePayload>('get_latest_network_stats')
      .then((data) => {
        if (data) setNetworkData(data);
      })
      .catch((err) => console.error('Initial stats error:', err));

    const unlistenPromise = listen<NetworkUpdatePayload>('network-update', (event) => {
      setNetworkData(event.payload);
    });

    return () => {
      unlistenPromise.then((unlisten) => unlisten());
    };
  }, []);

  const handleReset = useCallback(async () => {
    try {
      setResetting(true);
      await invoke('reset_session_stats');
      setTimeout(() => setResetting(false), 400);
    } catch (err) {
      console.error('Reset error:', err);
      setResetting(false);
    }
  }, []);

  // Classify active vs inactive processes
  // Any app that has transferred data (> 1 KB) or currently has active speed stays visible!
  const isProcessActive = (p: ProcessNetworkStats) => {
    const currentSpeed = p.download_speed + p.upload_speed;
    const totalSession = p.session_download + p.session_upload;
    if (p.is_system_noise && currentSpeed < 1024 && totalSession < 100 * 1024) {
      return false;
    }
    return currentSpeed > 0 || totalSession >= 1024;
  };

  // Process list with smart filtering and stable sorting
  const { displayedProcesses, activeCount, inactiveCount } = useMemo(() => {
    const list = networkData.processes || [];
    let active = 0;
    let inactive = 0;

    for (const p of list) {
      if (isProcessActive(p)) {
        active++;
      } else {
        inactive++;
      }
    }

    let filtered = list;

    // Filter by Active / Inactive rule
    if (!showInactive) {
      filtered = filtered.filter(isProcessActive);
    }

    // Filter by Route
    if (routeFilter === 'VPN') {
      filtered = filtered.filter(
        (p) => p.route_type === 'VPN' || p.route_type === 'HYBRID' || p.route_type === 'MT_VPN'
      );
    } else if (routeFilter === 'DIRECT') {
      filtered = filtered.filter((p) => p.route_type === 'DIRECT' || p.route_type === 'MT_DIR');
    }

    // Filter by Search Query
    if (searchQuery.trim()) {
      const q = searchQuery.toLowerCase().trim();
      filtered = filtered.filter(
        (p) =>
          p.name.toLowerCase().includes(q) ||
          p.pid.toString().includes(q) ||
          p.top_endpoints.some((ep) => ep.remote.toLowerCase().includes(q))
      );
    }

    // Sort according to user selection
    const sorted = [...filtered].sort((a, b) => {
      if (sortBy === 'DATA') {
        const aData = a.session_download + a.session_upload;
        const bData = b.session_download + b.session_upload;
        return (
          bData - aData ||
          (b.download_speed + b.upload_speed) - (a.download_speed + a.upload_speed) ||
          a.name.localeCompare(b.name)
        );
      } else if (sortBy === 'SPEED') {
        const aSpeed = a.download_speed + a.upload_speed;
        const bSpeed = b.download_speed + b.upload_speed;
        return (
          bSpeed - aSpeed ||
          (b.session_download + b.session_upload) - (a.session_download + a.session_upload) ||
          a.name.localeCompare(b.name)
        );
      } else {
        return a.name.localeCompare(b.name);
      }
    });

    return {
      displayedProcesses: sorted,
      activeCount: active,
      inactiveCount: inactive,
    };
  }, [networkData.processes, showInactive, routeFilter, searchQuery, sortBy]);

  const globalSessionTotal =
    networkData.global_session_download + networkData.global_session_upload;

  return (
    <div
      onContextMenu={(e) => e.preventDefault()}
      className="h-screen w-screen flex flex-col bg-obsidian-900 border border-white/[0.05] rounded-xl overflow-hidden shadow-2xl select-none"
    >
      {/* 1. Draggable Native TitleBar (Memoized for 144Hz zero-lag drag) */}
      <TitleBar
        onReset={handleReset}
        resetting={resetting}
        updateAvailable={Boolean(updateInfo?.hasUpdate)}
        latestVersion={updateInfo?.latestVersion}
        onOpenUpdate={handleOpenUpdate}
        onOpenMikroTik={() => setIsMikroTikModalOpen(true)}
        mikrotikStatus={mikrotikStatus}
      />

      {/* Update Notification Banner */}
      {updateInfo?.hasUpdate && !isUpdateBannerDismissed && (
        <div className="bg-cyan-electric/15 border-b border-cyan-neon/30 px-3 py-1 flex items-center justify-between text-[11px] select-none flex-shrink-0 animate-fadeIn">
          <div className="flex items-center gap-1.5 text-slate-200 min-w-0">
            <Sparkles className="w-3 h-3 text-cyan-neon animate-pulse flex-shrink-0" />
            <span className="truncate">
              New version <span className="text-cyan-neon font-bold">v{updateInfo.latestVersion}</span> is out!
            </span>
          </div>
          <div className="flex items-center gap-1.5 flex-shrink-0 ml-2">
            <button
              onClick={handleOpenUpdate}
              className="px-2 py-0.5 bg-cyan-neon text-obsidian-950 font-bold rounded text-[10px] hover:bg-cyan-glow transition-all flex items-center gap-1 shadow-sm shadow-cyan-neon/20"
            >
              <span>Download</span>
              <ExternalLink className="w-2.5 h-2.5" />
            </button>
            <button
              onClick={() => setIsUpdateBannerDismissed(true)}
              className="text-slate-400 hover:text-slate-200 text-xs px-1"
              title="Dismiss banner"
            >
              ✕
            </button>
          </div>
        </div>
      )}

      {/* 2. Global Speed Ticker Pill */}
      <SpeedTicker
        downloadSpeed={networkData.global_download_speed}
        uploadSpeed={networkData.global_upload_speed}
        sessionTotal={globalSessionTotal}
        activeCount={activeCount}
        routerStats={networkData.router_stats}
      />

      {/* 3. Compact Filter & Search Bar */}
      <div className="mx-3 mt-2.5 flex items-center justify-between gap-2 text-xs">
        {/* Search Input */}
        <div className="relative flex-1">
          <Search className="absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-slate-400" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search apps or IPs..."
            className="w-full bg-obsidian-800 border border-white/[0.05] rounded-md pl-8 pr-6 py-1.5 text-[11px] text-slate-200 placeholder-slate-400 focus:outline-none focus:border-cyan-neon/30 font-sans transition-colors"
          />
          {searchQuery && (
            <button
              onClick={() => setSearchQuery('')}
              className="absolute right-2 top-1/2 -translate-y-1/2 text-[10px] text-slate-400 hover:text-slate-200"
            >
              ✕
            </button>
          )}
        </div>

        {/* Route Filter Pills */}
        <div className="flex items-center gap-0.5 bg-obsidian-800 p-0.5 rounded-md border border-white/[0.05]">
          <button
            onClick={() => setRouteFilter('ALL')}
            className={`px-2 py-1 rounded text-[10px] font-medium transition-colors ${
              routeFilter === 'ALL'
                ? 'bg-white/[0.08] text-white'
                : 'text-slate-400 hover:text-slate-200'
            }`}
          >
            All
          </button>
          <button
            onClick={() => setRouteFilter('VPN')}
            className={`px-2 py-1 rounded text-[10px] font-medium transition-colors ${
              routeFilter === 'VPN'
                ? 'bg-cyan-electric/20 text-cyan-neon'
                : 'text-slate-400 hover:text-slate-200'
            }`}
          >
            VPN
          </button>
          <button
            onClick={() => setRouteFilter('DIRECT')}
            className={`px-2 py-1 rounded text-[10px] font-medium transition-colors ${
              routeFilter === 'DIRECT'
                ? 'bg-white/[0.08] text-slate-200'
                : 'text-slate-400 hover:text-slate-200'
            }`}
          >
            DIR
          </button>
        </div>
      </div>

      {/* 4. Process List Area */}
      <div className="flex-1 flex flex-col min-h-0 mx-3 mt-2.5 mb-2 rounded-lg bg-obsidian-850 border border-white/[0.05] overflow-hidden">
        {/* Interactive Sort Sub-header */}
        <div className="px-3.5 py-1.5 bg-obsidian-800/80 border-b border-white/[0.04] flex items-center justify-between text-[10px] font-mono uppercase tracking-wider text-slate-400 select-none">
          <button
            onClick={() => setSortBy((prev) => (prev === 'NAME' ? 'DATA' : 'NAME'))}
            className={`flex items-center gap-1 hover:text-slate-200 transition-colors ${
              sortBy === 'NAME' ? 'text-cyan-neon font-bold' : 'text-slate-400'
            }`}
            title="Sort alphabetically by application name"
          >
            <span>Application</span>
            {sortBy === 'NAME' && <span className="text-[9px]">▲</span>}
          </button>

          <button
            onClick={() => setSortBy((prev) => (prev === 'DATA' ? 'SPEED' : 'DATA'))}
            className={`flex items-center gap-1.5 pr-4 hover:text-slate-200 transition-colors ${
              sortBy === 'DATA' || sortBy === 'SPEED' ? 'text-cyan-neon font-bold' : 'text-slate-400'
            }`}
            title="Click to toggle sorting: Total Session Data vs Real-time Speed"
          >
            <span className="font-semibold">
              {sortBy === 'DATA'
                ? 'Total Data (Max)'
                : sortBy === 'SPEED'
                ? 'Realtime Speed'
                : 'Speed / Data'}
            </span>
            <span className="text-[8px] bg-white/[0.06] px-1 py-[0.5px] rounded text-cyan-neon font-bold">
              {sortBy === 'DATA' ? 'DATA ↓' : sortBy === 'SPEED' ? 'SPEED ↓' : '▼'}
            </span>
          </button>
        </div>

        {/* List items or Idle state */}
        <div className="flex-1 overflow-y-auto min-h-0 pb-1.5">
          {displayedProcesses.length === 0 ? (
            <RadarIdle
              message={activeCount === 0 ? "Network Quiet" : "No Matching Apps"}
              subMessage={activeCount === 0 ? "No active network consumption detected" : "Try clearing the search query"}
            />
          ) : (
            displayedProcesses.map((proc) => (
              <ProcessRow
                key={proc.name}
                process={proc}
                isExpanded={expandedApps.has(proc.name)}
                onToggleExpand={() => toggleExpand(proc.name)}
                mikrotikConfig={mikrotikConfig}
                isElevated={networkData.is_elevated}
                onRuleSaved={loadMikroTikConfig}
              />
            ))
          )}
        </div>
      </div>

      {/* 5. Minimal Status Footer */}
      <div className="h-7 px-3.5 bg-obsidian-950 border-t border-white/[0.04] flex items-center justify-between text-[10px] font-mono text-slate-400 select-none flex-shrink-0">
        {/* Toggle dormant/inactive processes */}
        <button
          onClick={() => setShowInactive(!showInactive)}
          className="flex items-center gap-1 text-slate-400 hover:text-slate-200 transition-colors"
          title="Toggle visibility of dormant background apps"
        >
          {showInactive ? (
            <>
              <EyeOff className="w-2.5 h-2.5" />
              <span>Hide Inactive</span>
            </>
          ) : (
            <>
              <Eye className="w-2.5 h-2.5" />
              <span>Show Inactive ({inactiveCount})</span>
            </>
          )}
        </button>

        {/* GitHub Updates Check button */}
        <button
          onClick={() => checkUpdates(true)}
          disabled={checkingUpdate}
          className="flex items-center gap-1 text-slate-400 hover:text-cyan-neon transition-colors"
          title="Check for updates on GitHub"
        >
          {checkingUpdate ? (
            <>
              <RefreshCw className="w-2.5 h-2.5 animate-spin text-cyan-neon" />
              <span>Checking...</span>
            </>
          ) : updateStatusText ? (
            <span className={updateInfo?.hasUpdate ? 'text-cyan-neon font-semibold' : 'text-slate-300'}>
              {updateStatusText}
            </span>
          ) : updateInfo?.hasUpdate ? (
            <span className="text-cyan-neon font-semibold flex items-center gap-1 animate-pulse">
              <span>⚡ v{updateInfo.latestVersion}</span>
            </span>
          ) : (
            <span>v{CURRENT_VERSION}</span>
          )}
        </button>

        {/* Mode & Health */}
        <div className="flex items-center gap-1.5">
          <span className="w-1.5 h-1.5 rounded-full bg-cyan-neon" />
          <span className="text-slate-400">
            {networkData.is_elevated ? 'Kernel EStats' : 'Socket PID'}
          </span>
        </div>
      </div>

      {/* MikroTik RouterOS Configuration Modal */}
      <MikroTikModal
        isOpen={isMikroTikModalOpen}
        onClose={() => setIsMikroTikModalOpen(false)}
        onConfigSaved={loadMikroTikConfig}
      />
    </div>
  );
}
