import { useState, useEffect, useMemo, useCallback, useRef, useLayoutEffect } from 'react';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { TitleBar } from './components/TitleBar';
import { SpeedTicker } from './components/SpeedTicker';
import { ProcessRow } from './components/ProcessRow';
import { RadarIdle } from './components/RadarIdle';
import { MikroTikModal } from './components/MikroTikModal';
import { IpLookupView } from './components/IpLookupView';
import { NetworkUpdatePayload, ProcessNetworkStats, MikroTikConfig } from './types';
import { Search, Eye, EyeOff, Sparkles, ExternalLink, RefreshCw, Shield } from 'lucide-react';
import {
  fetchLatestRelease,
  openExternalUrl,
  CURRENT_VERSION,
  UpdateInfo,
} from './utils/updater';
import { useTheme } from './utils/theme';
import { useUiScale } from './utils/uiScale';

export default function App() {
  const { themeMode, setThemeMode } = useTheme();
  const { zoomPercent, showZoomToast, resetScale } = useUiScale();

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

  const [activeView, setActiveView] = useState<'monitor' | 'ip-lookup'>('monitor');
  const [searchQuery, setSearchQuery] = useState('');
  const [routeFilter, setRouteFilter] = useState<'ALL' | 'VPN' | 'DIRECT'>('ALL');
  const [showSystemIdle, setShowSystemIdle] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [sortBy, setSortBy] = useState<'DATA' | 'SPEED' | 'NAME'>('DATA');
  const [expandedApps, setExpandedApps] = useState<Set<string>>(new Set());
  const [isListHovered, setIsListHovered] = useState(false);

  // Update checking state
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateStatusText, setUpdateStatusText] = useState<string | null>(null);
  const [isUpdateBannerDismissed, setIsUpdateBannerDismissed] = useState(false);

  // MikroTik modal & config state
  const [isMikroTikModalOpen, setIsMikroTikModalOpen] = useState(false);
  const [mikrotikConfig, setMikrotikConfig] = useState<MikroTikConfig | null>(null);

  const updateTimerRef = useRef<number | null>(null);
  const resetTimerRef = useRef<number | null>(null);
  const listContainerRef = useRef<HTMLDivElement | null>(null);
  const prevRowOffsetsRef = useRef<Map<string, number>>(new Map());
  const prevOrderSignatureRef = useRef<string>('');
  const lockedOrderRef = useRef<string[]>([]);
  const filterKeyRef = useRef<string>('');
  const skipFlipRef = useRef(false);

  useEffect(() => {
    return () => {
      if (updateTimerRef.current) window.clearTimeout(updateTimerRef.current);
      if (resetTimerRef.current) window.clearTimeout(resetTimerRef.current);
    };
  }, []);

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

  // Prevent browser default context menu
  useEffect(() => {
    const handleContextMenu = (e: MouseEvent) => e.preventDefault();
    window.addEventListener('contextmenu', handleContextMenu);
    return () => window.removeEventListener('contextmenu', handleContextMenu);
  }, []);

  const toggleExpand = useCallback((appName: string) => {
    skipFlipRef.current = true;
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

  const handleOpenMikroTik = useCallback(() => {
    setIsMikroTikModalOpen(true);
  }, []);

  const handleCloseMikroTik = useCallback(() => {
    setIsMikroTikModalOpen(false);
  }, []);

  const handleToggleIpLookup = useCallback(() => {
    setActiveView((prev) => (prev === 'ip-lookup' ? 'monitor' : 'ip-lookup'));
  }, []);

  const handleBackToMonitor = useCallback(() => {
    setActiveView('monitor');
  }, []);

  const checkUpdates = useCallback(async (isManual = false) => {
    if (updateTimerRef.current) {
      window.clearTimeout(updateTimerRef.current);
      updateTimerRef.current = null;
    }

    try {
      if (isManual) setCheckingUpdate(true);
      const info = await fetchLatestRelease();
      setUpdateInfo(info);
      if (info.hasUpdate) {
        setIsUpdateBannerDismissed(false);
        if (isManual) {
          setUpdateStatusText(`v${info.latestVersion} available`);
        }
      } else if (isManual) {
        setUpdateStatusText('Up to date');
        updateTimerRef.current = window.setTimeout(() => setUpdateStatusText(null), 3200);
      }
    } catch (err) {
      console.warn('Check update error:', err);
      if (isManual) {
        setUpdateStatusText('Update check failed');
        updateTimerRef.current = window.setTimeout(() => setUpdateStatusText(null), 3000);
      }
    } finally {
      if (isManual) setCheckingUpdate(false);
    }
  }, []);

  // Silent background check on launch
  useEffect(() => {
    const timer = window.setTimeout(() => {
      checkUpdates(false);
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [checkUpdates]);

  // Tray update event listener
  useEffect(() => {
    let cancelled = false;
    let unlistenFn: (() => void) | undefined;

    listen('check-for-updates', () => {
      checkUpdates(true);
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else unlistenFn = unlisten;
    });

    return () => {
      cancelled = true;
      unlistenFn?.();
    };
  }, [checkUpdates]);

  const handleOpenUpdate = useCallback(() => {
    if (updateInfo) {
      openExternalUrl(updateInfo.downloadUrl || updateInfo.releaseUrl);
    }
  }, [updateInfo]);

  // Telemetry event subscription
  useEffect(() => {
    let cancelled = false;
    let unlistenFn: (() => void) | undefined;

    invoke<NetworkUpdatePayload>('get_latest_network_stats')
      .then((data) => {
        if (!cancelled && data) setNetworkData(data);
      })
      .catch((err) => console.error('Initial stats error:', err));

    listen<NetworkUpdatePayload>('network-update', (event) => {
      if (!cancelled) setNetworkData(event.payload);
    }).then((unlisten) => {
      if (cancelled) unlisten();
      else unlistenFn = unlisten;
    });

    return () => {
      cancelled = true;
      unlistenFn?.();
    };
  }, []);

  const handleReset = useCallback(async () => {
    if (resetTimerRef.current) window.clearTimeout(resetTimerRef.current);
    try {
      setResetting(true);
      await invoke('reset_session_stats');
      resetTimerRef.current = window.setTimeout(() => setResetting(false), 400);
    } catch (err) {
      console.error('Reset error:', err);
      setResetting(false);
    }
  }, []);

  const handleElevate = useCallback(async () => {
    try {
      await invoke('restart_as_admin');
    } catch (err) {
      console.warn('Elevation cancelled or failed:', err);
    }
  }, []);

  const { displayedProcesses, userApps, systemApps, activeTrafficCount, hiddenSystemCount } =
    useMemo(() => {
      const list = networkData.processes || [];
      let activeTraffic = 0;
      let totalSys = 0;

      for (const p of list) {
        if (!p.is_system_noise) {
          if (p.download_speed + p.upload_speed > 0 || p.session_download + p.session_upload > 0) {
            activeTraffic++;
          }
        } else {
          totalSys++;
        }
      }

      // Strictly separate user applications from Windows system / driver / background services
      let filtered = showSystemIdle ? list : list.filter((p) => !p.is_system_noise);

      if (routeFilter === 'VPN') {
        filtered = filtered.filter(
          (p) => p.route_type === 'VPN' || p.route_type === 'HYBRID' || p.route_type === 'MT_VPN'
        );
      } else if (routeFilter === 'DIRECT') {
        filtered = filtered.filter(
          (p) => p.route_type === 'DIRECT' || p.route_type === 'HYBRID' || p.route_type === 'MT_DIR'
        );
      }

      if (searchQuery.trim()) {
        const q = searchQuery.toLowerCase().trim();
        filtered = filtered.filter(
          (p) =>
            p.name.toLowerCase().includes(q) ||
            p.pid.toString().includes(q) ||
            p.top_endpoints.some((ep) => ep.remote.toLowerCase().includes(q))
        );
      }

      const sortFn = (a: ProcessNetworkStats, b: ProcessNetworkStats) => {
        const aData = a.session_download + a.session_upload;
        const bData = b.session_download + b.session_upload;
        const aSpeed = a.download_speed + a.upload_speed;
        const bSpeed = b.download_speed + b.upload_speed;

        if (sortBy === 'DATA') {
          return (
            bData - aData ||
            bSpeed - aSpeed ||
            b.active_sockets - a.active_sockets ||
            a.name.localeCompare(b.name)
          );
        } else if (sortBy === 'SPEED') {
          return (
            bSpeed - aSpeed ||
            bData - aData ||
            b.active_sockets - a.active_sockets ||
            a.name.localeCompare(b.name)
          );
        }
        return a.name.localeCompare(b.name);
      };

      // Keep User Apps and Windows System processes in separate groups even when System is toggled on
      const sortedUsers = filtered.filter((p) => !p.is_system_noise).sort(sortFn);
      const sortedSys = filtered.filter((p) => p.is_system_noise).sort(sortFn);
      const sorted = [...sortedUsers, ...sortedSys];

      const currentFilterKey = `${sortBy}|${routeFilter}|${showSystemIdle}|${searchQuery}`;
      const filterChanged = filterKeyRef.current !== currentFilterKey;
      filterKeyRef.current = currentFilterKey;

      let finalUsers = sortedUsers;
      let finalSys = sortedSys;
      let finalOrdered = sorted;

      if (!filterChanged && isListHovered && lockedOrderRef.current.length > 0) {
        const rank = new Map<string, number>();
        lockedOrderRef.current.forEach((name, idx) => rank.set(name, idx));
        const applyLock = (arr: ProcessNetworkStats[]) =>
          [...arr].sort((a, b) => {
            const ra = rank.get(a.name);
            const rb = rank.get(b.name);
            if (ra !== undefined && rb !== undefined) return ra - rb;
            if (ra !== undefined) return -1;
            if (rb !== undefined) return 1;
            return 0;
          });
        finalUsers = applyLock(sortedUsers);
        finalSys = applyLock(sortedSys);
        finalOrdered = [...finalUsers, ...finalSys];
      } else {
        lockedOrderRef.current = sorted.map((p) => p.name);
      }

      return {
        displayedProcesses: finalOrdered,
        userApps: finalUsers,
        systemApps: finalSys,
        activeTrafficCount: activeTraffic,
        hiddenSystemCount: totalSys,
      };
    }, [networkData.processes, showSystemIdle, routeFilter, searchQuery, sortBy, isListHovered]);

  // Scroll-safe FLIP animation ONLY when the actual row order changes and pointer isn't hovered
  const orderSignature = useMemo(
    () => displayedProcesses.map((p) => p.name).join('\0'),
    [displayedProcesses]
  );

  useLayoutEffect(() => {
    const container = listContainerRef.current;
    if (!container) return;

    const prefersReduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    const rows = Array.from(container.querySelectorAll<HTMLElement>('[data-row-key]'));
    const nextOffsets = new Map<string, number>();

    for (const el of rows) {
      const key = el.dataset.rowKey;
      if (key) nextOffsets.set(key, el.offsetTop);
    }

    const orderChanged = orderSignature !== prevOrderSignatureRef.current;
    if (
      !prefersReduced &&
      !skipFlipRef.current &&
      !isListHovered &&
      orderChanged &&
      prevRowOffsetsRef.current.size > 0
    ) {
      for (const el of rows) {
        const key = el.dataset.rowKey;
        if (!key) continue;
        const prevTop = prevRowOffsetsRef.current.get(key);
        const nextTop = nextOffsets.get(key);
        if (prevTop === undefined || nextTop === undefined) continue;

        const delta = prevTop - nextTop;
        if (Math.abs(delta) > 2 && Math.abs(delta) < 320) {
          for (const anim of el.getAnimations()) anim.cancel();
          el.animate(
            [{ transform: `translateY(${delta}px)` }, { transform: 'translateY(0)' }],
            {
              duration: 190,
              easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
            }
          );
        }
      }
    }

    skipFlipRef.current = false;
    prevOrderSignatureRef.current = orderSignature;
    prevRowOffsetsRef.current = nextOffsets;
  }, [orderSignature, displayedProcesses, isListHovered]);

  const globalSessionTotal =
    networkData.global_session_download + networkData.global_session_upload;

  const emptySubMessage = useMemo(() => {
    if (searchQuery.trim() && routeFilter !== 'ALL') {
      return 'Clear search or route filter';
    }
    if (searchQuery.trim()) {
      return 'Try a different app name or IP';
    }
    if (routeFilter !== 'ALL') {
      return `No ${routeFilter === 'VPN' ? 'VPN' : 'Direct'} apps right now`;
    }
    return 'Waiting for network activity';
  }, [searchQuery, routeFilter]);

  return (
    <div
      onContextMenu={(e) => e.preventDefault()}
      className="h-screen w-screen flex flex-col bg-[var(--bg-base)] border border-[var(--border-default)] overflow-hidden select-none"
    >
      {/* 1. Draggable TitleBar */}
      <TitleBar
        onReset={handleReset}
        resetting={resetting}
        updateAvailable={Boolean(updateInfo?.hasUpdate)}
        latestVersion={updateInfo?.latestVersion}
        onOpenUpdate={handleOpenUpdate}
        onOpenMikroTik={handleOpenMikroTik}
        mikrotikStatus={mikrotikStatus}
        onToggleIpLookup={handleToggleIpLookup}
        ipLookupActive={activeView === 'ip-lookup'}
        themeMode={themeMode}
        onChangeTheme={setThemeMode}
      />

      {/* Update Notification Banner */}
      {updateInfo?.hasUpdate && !isUpdateBannerDismissed && (
        <div className="bg-[var(--accent-tint)] border-b border-[var(--accent-border)] px-3.5 py-1.5 flex items-center justify-between text-xs select-none flex-shrink-0 animate-fadeIn">
          <div className="flex items-center gap-2 text-[var(--text-primary)] min-w-0">
            <Sparkles className="w-3.5 h-3.5 text-[var(--accent)] flex-shrink-0" />
            <span className="truncate">
              <span className="text-[var(--accent)] font-semibold">v{updateInfo.latestVersion}</span>{' '}
              available
            </span>
          </div>
          <div className="flex items-center gap-2 flex-shrink-0 ml-2">
            <button
              type="button"
              onClick={handleOpenUpdate}
              className="px-2.5 py-0.5 bg-[var(--accent)] text-[var(--on-accent)] font-semibold rounded-md text-[0.6875rem] hover:opacity-90 transition-opacity flex items-center gap-1 active:scale-95"
            >
              <span>Update</span>
              <ExternalLink className="w-3 h-3" />
            </button>
            <button
              type="button"
              onClick={() => setIsUpdateBannerDismissed(true)}
              className="text-[var(--text-muted)] hover:text-[var(--text-primary)] text-xs px-1"
              title="Dismiss"
            >
              ✕
            </button>
          </div>
        </div>
      )}

      {activeView === 'ip-lookup' ? (
        <IpLookupView onBack={handleBackToMonitor} />
      ) : (
        <>
          {/* 2. Global Speed Ticker */}
          <SpeedTicker
            downloadSpeed={networkData.global_download_speed}
            uploadSpeed={networkData.global_upload_speed}
            sessionTotal={globalSessionTotal}
            activeCount={activeTrafficCount}
            routerStats={networkData.router_stats}
          />

          {/* 3. Filter & Search Bar */}
          <div className="mx-3.5 mt-3 flex items-center justify-between gap-2.5">
            <div className="relative flex-1 min-w-0">
              <Search className="absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-[var(--text-muted)] pointer-events-none" />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Filter apps or IPs..."
                className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg pl-8 pr-7 py-1.5 text-xs text-[var(--text-primary)] placeholder-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)] font-sans transition-colors"
              />
              {searchQuery && (
                <button
                  type="button"
                  onClick={() => setSearchQuery('')}
                  className="absolute right-2 top-1/2 -translate-y-1/2 text-[0.6875rem] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                  title="Clear search"
                >
                  ✕
                </button>
              )}
            </div>

            {/* Route Filter Pills */}
            <div className="flex items-center gap-0.5 bg-[var(--bg-surface)] p-0.5 rounded-lg border border-[var(--border-default)] flex-shrink-0">
              <button
                type="button"
                onClick={() => setRouteFilter('ALL')}
                className={`px-2.5 py-1 rounded-md text-[0.6875rem] font-medium transition-colors duration-150 ${
                  routeFilter === 'ALL'
                    ? 'bg-[var(--bg-active-pill)] text-[var(--text-primary)]'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                }`}
              >
                All
              </button>
              <button
                type="button"
                onClick={() => setRouteFilter('VPN')}
                className={`px-2.5 py-1 rounded-md text-[0.6875rem] font-medium transition-colors duration-150 ${
                  routeFilter === 'VPN'
                    ? 'bg-[var(--accent-tint)] text-[var(--accent)]'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                }`}
              >
                VPN
              </button>
              <button
                type="button"
                onClick={() => setRouteFilter('DIRECT')}
                className={`px-2.5 py-1 rounded-md text-[0.6875rem] font-medium transition-colors duration-150 ${
                  routeFilter === 'DIRECT'
                    ? 'bg-[var(--bg-active-pill)] text-[var(--text-primary)]'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                }`}
              >
                Direct
              </button>
            </div>
          </div>

          {/* 4. Process List Card */}
          <div className="flex-1 flex flex-col min-h-0 mx-3.5 mt-3 mb-2.5 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-default)] shadow-[var(--card-shadow)] overflow-hidden">
            {/* Sort Header */}
            <div className="px-3.5 py-2 bg-[var(--bg-surface-alt)] border-b border-[var(--border-subtle)] flex items-center justify-between text-[0.6875rem] font-mono uppercase tracking-wider select-none">
              <button
                type="button"
                onClick={() => setSortBy((prev) => (prev === 'NAME' ? 'DATA' : 'NAME'))}
                className={`flex items-center gap-1 transition-colors ${
                  sortBy === 'NAME'
                    ? 'text-[var(--accent)] font-semibold'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                }`}
                title="Sort by name"
              >
                <span>Application</span>
                {sortBy === 'NAME' && <span className="text-[0.625rem]">▲</span>}
              </button>

              <button
                type="button"
                onClick={() => setSortBy((prev) => (prev === 'DATA' ? 'SPEED' : 'DATA'))}
                className={`flex items-center gap-1.5 pr-6 transition-colors ${
                  sortBy === 'DATA' || sortBy === 'SPEED'
                    ? 'text-[var(--accent)] font-semibold'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                }`}
                title="Toggle Data vs Live Speed sort"
              >
                <span>{sortBy === 'SPEED' ? 'Speed' : 'Data'}</span>
                <span className="text-[0.625rem] px-1.5 py-0.5 rounded bg-[var(--accent-tint)] text-[var(--accent)] font-semibold">
                  {sortBy === 'SPEED' ? 'LIVE ↓' : 'TOTAL ↓'}
                </span>
              </button>
            </div>

            {/* Rows / Idle */}
            <div
              ref={listContainerRef}
              onMouseEnter={() => setIsListHovered(true)}
              onMouseLeave={() => setIsListHovered(false)}
              className="relative flex-1 overflow-y-auto min-h-0"
            >
              {displayedProcesses.length === 0 ? (
                <RadarIdle
                  message={activeTrafficCount === 0 ? 'No traffic' : 'No matches'}
                  subMessage={emptySubMessage}
                />
              ) : (
                <>
                  {userApps.map((proc) => (
                    <ProcessRow
                      key={proc.name}
                      process={proc}
                      isExpanded={expandedApps.has(proc.name)}
                      onToggleExpand={toggleExpand}
                      mikrotikConfig={mikrotikConfig}
                      isElevated={networkData.is_elevated}
                      onRuleSaved={loadMikroTikConfig}
                    />
                  ))}

                  {showSystemIdle && systemApps.length > 0 && (
                    <>
                      <div className="px-3.5 py-1.5 bg-[var(--bg-canvas)] border-y border-[var(--border-default)] flex items-center justify-between text-[0.65625rem] font-mono uppercase tracking-wider text-[var(--text-muted)]">
                        <span>Windows & Background</span>
                        <span>{systemApps.length}</span>
                      </div>
                      {systemApps.map((proc) => (
                        <ProcessRow
                          key={proc.name}
                          process={proc}
                          isExpanded={expandedApps.has(proc.name)}
                          onToggleExpand={toggleExpand}
                          mikrotikConfig={mikrotikConfig}
                          isElevated={networkData.is_elevated}
                          onRuleSaved={loadMikroTikConfig}
                        />
                      ))}
                    </>
                  )}
                </>
              )}
            </div>
          </div>
        </>
      )}

      {/* 5. Minimal Status Footer */}
      <div className="h-8 px-3.5 bg-[var(--bg-canvas)] border-t border-[var(--border-default)] flex items-center justify-between text-[0.6875rem] font-mono text-[var(--text-muted)] select-none flex-shrink-0">
        {activeView === 'monitor' ? (
          <button
            type="button"
            onClick={() => setShowSystemIdle((prev) => !prev)}
            className="flex items-center gap-1.5 text-[var(--text-muted)] hover:text-[var(--text-primary)] transition-colors"
            title="Toggle background Windows services"
          >
            {showSystemIdle ? (
              <>
                <EyeOff className="w-3 h-3" />
                <span>Hide system</span>
              </>
            ) : (
              <>
                <Eye className="w-3 h-3" />
                <span>Show system ({hiddenSystemCount})</span>
              </>
            )}
          </button>
        ) : (
          <span className="text-[var(--text-muted)]">ip-api.com</span>
        )}

        <button
          type="button"
          onClick={() => checkUpdates(true)}
          disabled={checkingUpdate}
          className="flex items-center gap-1 text-[var(--text-muted)] hover:text-[var(--accent)] transition-colors"
          title="Check for updates"
        >
          {checkingUpdate ? (
            <>
              <RefreshCw className="w-3 h-3 animate-spin text-[var(--accent)]" />
              <span>Checking...</span>
            </>
          ) : updateStatusText ? (
            <span
              className={
                updateInfo?.hasUpdate
                  ? 'text-[var(--accent)] font-semibold'
                  : 'text-[var(--text-primary)]'
              }
            >
              {updateStatusText}
            </span>
          ) : updateInfo?.hasUpdate ? (
            <span className="text-[var(--accent)] font-semibold">
              v{updateInfo.latestVersion} ready
            </span>
          ) : (
            <span>v{CURRENT_VERSION}</span>
          )}
        </button>

        {networkData.is_elevated ? (
          <div className="flex items-center gap-1.5" title="Running with Administrator EStats">
            <span className="w-1.5 h-1.5 rounded-full bg-[var(--accent)]" />
            <span className="text-[var(--text-secondary)]">Kernel EStats</span>
          </div>
        ) : (
          <button
            type="button"
            onClick={handleElevate}
            className="flex items-center gap-1.5 text-[var(--text-muted)] hover:text-[var(--accent)] transition-colors"
            title="Click to restart as Admin for exact Kernel EStats"
          >
            <Shield className="w-3 h-3" />
            <span>Socket Mode</span>
          </button>
        )}
      </div>

      {/* Ctrl+Scroll UI Zoom Toast */}
      {showZoomToast && (
        <button
          type="button"
          onClick={resetScale}
          title="Click or press Ctrl+0 to reset zoom"
          className="fixed bottom-10 left-1/2 -translate-x-1/2 z-50 px-3 py-1 rounded-full bg-[var(--bg-surface)] border border-[var(--accent-border)] text-[var(--accent)] shadow-[var(--modal-shadow)] text-[0.6875rem] font-mono font-semibold flex items-center gap-1.5 animate-fadeIn hover:bg-[var(--accent-tint)] transition-colors"
        >
          <span>{zoomPercent}%</span>
          {zoomPercent !== 100 && (
            <span className="text-[var(--text-muted)] font-normal">· Ctrl+0</span>
          )}
        </button>
      )}

      {/* MikroTik Configuration Modal */}
      <MikroTikModal
        isOpen={isMikroTikModalOpen}
        onClose={handleCloseMikroTik}
        onConfigSaved={loadMikroTikConfig}
      />
    </div>
  );
}
