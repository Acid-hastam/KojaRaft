import React, { memo, useState, useEffect, useRef, useMemo } from 'react';
import {
  Server,
  ChevronDown,
  Check,
  Copy,
  Plus,
  Minus,
  Router,
  AlertCircle,
  Activity,
  Trash2,
} from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { ProcessNetworkStats, MikroTikConfig, AppAutoSyncRule } from '../types';
import { formatSpeed, formatBytes } from '../utils/format';

interface ProcessRowProps {
  process: ProcessNetworkStats;
  isExpanded: boolean;
  onToggleExpand: (appName: string) => void;
  mikrotikConfig?: MikroTikConfig | null;
  isElevated?: boolean;
  onRuleSaved?: () => void;
}

function extractBareIp(remote: string): string {
  const trimmed = remote.trim();
  if (trimmed.startsWith('[')) {
    const endBracket = trimmed.indexOf(']');
    if (endBracket > 1) return trimmed.slice(1, endBracket);
  }
  const lastColon = trimmed.lastIndexOf(':');
  if (lastColon > 0 && trimmed.indexOf(':') === lastColon) {
    return trimmed.slice(0, lastColon);
  }
  return trimmed;
}

export const ProcessRow: React.FC<ProcessRowProps> = memo(({
  process,
  isExpanded,
  onToggleExpand,
  mikrotikConfig,
  isElevated = false,
  onRuleSaved,
}) => {
  const [copiedIp, setCopiedIp] = useState<string | null>(null);
  const [activeMtMenuRemote, setActiveMtMenuRemote] = useState<string | null>(null);
  const [mtFeedback, setMtFeedback] = useState<{
    remote: string;
    message: string;
    isError?: boolean;
  } | null>(null);

  // Keep drawer mounted during the 200ms CSS Grid collapse animation
  const [shouldRenderDrawer, setShouldRenderDrawer] = useState(isExpanded);
  const drawerTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (drawerTimerRef.current) {
      window.clearTimeout(drawerTimerRef.current);
      drawerTimerRef.current = null;
    }
    if (isExpanded) {
      setShouldRenderDrawer(true);
    } else {
      drawerTimerRef.current = window.setTimeout(() => {
        setShouldRenderDrawer(false);
        setActiveMtMenuRemote(null);
      }, 210);
    }
    return () => {
      if (drawerTimerRef.current) window.clearTimeout(drawerTimerRef.current);
    };
  }, [isExpanded]);

  const appKey = process.name.toLowerCase();
  const existingRule = mikrotikConfig?.auto_sync_rules?.[appKey];
  const defaultTargetList = mikrotikConfig?.default_target_list || 'Bypass-VPN';
  const mikrotikEnabled = Boolean(mikrotikConfig?.enabled);

  const [autoSyncEnabled, setAutoSyncEnabled] = useState(existingRule?.enabled ?? false);
  const [autoSyncList, setAutoSyncList] = useState(
    existingRule?.target_list || defaultTargetList
  );
  const [cleanupOnExit, setCleanupOnExit] = useState(existingRule?.cleanup_on_exit ?? false);
  const [cleaningUp, setCleaningUp] = useState(false);
  const [showLiveTraffic, setShowLiveTraffic] = useState(false);

  const feedbackTimerRef = useRef<number | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (feedbackTimerRef.current) window.clearTimeout(feedbackTimerRef.current);
      if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  useEffect(() => {
    if (existingRule) {
      setAutoSyncEnabled(existingRule.enabled);
      setAutoSyncList(existingRule.target_list);
      setCleanupOnExit(existingRule.cleanup_on_exit ?? false);
    } else {
      setAutoSyncEnabled(false);
      setAutoSyncList(defaultTargetList);
      setCleanupOnExit(false);
    }
  }, [existingRule, defaultTargetList]);

  const showFeedback = (remote: string, message: string, isError = false, duration = 2600) => {
    if (feedbackTimerRef.current) window.clearTimeout(feedbackTimerRef.current);
    setMtFeedback({ remote, message, isError });
    feedbackTimerRef.current = window.setTimeout(() => {
      setMtFeedback(null);
    }, duration);
  };

  const currentSpeed = process.download_speed + process.upload_speed;
  const totalSession = process.session_download + process.session_upload;
  const isTrafficActive = currentSpeed > 100;

  // Keep endpoint list static & predictable when Live traffic is OFF so IPs don't jump
  // up and down by usage; sort by live speed/bytes only when Live traffic is toggled ON.
  const displayedEndpoints = useMemo(() => {
    const eps = [...process.top_endpoints];
    return eps.sort((a, b) => {
      const aTcp = a.protocol === 'TCP' ? 1 : 0;
      const bTcp = b.protocol === 'TCP' ? 1 : 0;
      const aExt =
        !a.remote.startsWith('127.') &&
        !a.remote.startsWith('0.0.0.0') &&
        !a.remote.startsWith('[::]') &&
        !a.remote.startsWith('udp://')
          ? 1
          : 0;
      const bExt =
        !b.remote.startsWith('127.') &&
        !b.remote.startsWith('0.0.0.0') &&
        !b.remote.startsWith('[::]') &&
        !b.remote.startsWith('udp://')
          ? 1
          : 0;

      if (showLiveTraffic) {
        const aSpd = a.download_speed + a.upload_speed;
        const bSpd = b.download_speed + b.upload_speed;
        return (
          bSpd - aSpd ||
          b.total_bytes - a.total_bytes ||
          bTcp - aTcp ||
          bExt - aExt ||
          a.remote.localeCompare(b.remote)
        );
      }

      return bTcp - aTcp || bExt - aExt || a.remote.localeCompare(b.remote);
    });
  }, [process.top_endpoints, showLiveTraffic]);

  const baseLists =
    mikrotikConfig?.custom_address_lists && mikrotikConfig.custom_address_lists.length > 0
      ? mikrotikConfig.custom_address_lists
      : ['Bypass-VPN', 'Tunnel-VPN', 'Iran-Direct', 'Gaming-Proxy'];

  const availableLists = baseLists.includes(autoSyncList)
    ? baseLists
    : [...baseLists, autoSyncList];

  const handleCopyIp = (text: string, e: React.MouseEvent) => {
    e.stopPropagation();
    navigator.clipboard.writeText(text);
    setCopiedIp(text);
    if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
    copyTimerRef.current = window.setTimeout(() => {
      setCopiedIp(null);
    }, 1500);
  };

  const handleSaveRule = async (enabled: boolean, list: string, cleanup: boolean) => {
    const rule: AppAutoSyncRule = {
      enabled,
      target_list: list,
      timeout: mikrotikConfig?.default_timeout ?? null,
      cleanup_on_exit: cleanup,
    };
    try {
      await invoke('set_app_auto_sync_rule', { appName: process.name, rule });
      onRuleSaved?.();
    } catch (err: any) {
      showFeedback('__global__', String(err?.message || err), true, 3500);
    }
  };

  const handleToggleAutoSync = () => {
    const next = !autoSyncEnabled;
    setAutoSyncEnabled(next);
    handleSaveRule(next, autoSyncList, cleanupOnExit);
  };

  const handleTargetListChange = (e: React.ChangeEvent<HTMLSelectElement>) => {
    const nextList = e.target.value;
    setAutoSyncList(nextList);
    handleSaveRule(autoSyncEnabled, nextList, cleanupOnExit);
  };

  const handleToggleCleanupOnExit = () => {
    const nextCleanup = !cleanupOnExit;
    setCleanupOnExit(nextCleanup);
    handleSaveRule(autoSyncEnabled, autoSyncList, nextCleanup);
  };

  const handleManualPurgeRouterEntries = async () => {
    try {
      setCleaningUp(true);
      const deletedCount = await invoke<number>('cleanup_app_mikrotik_entries', {
        appName: process.name,
      });
      showFeedback(
        '__global__',
        deletedCount > 0
          ? `Purged ${deletedCount} router entries`
          : 'No router entries found'
      );
    } catch (err: any) {
      showFeedback('__global__', String(err?.message || err), true, 3500);
    } finally {
      setCleaningUp(false);
    }
  };

  const handleAddToMikroTik = async (listName: string, remote: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setActiveMtMenuRemote(null);
    const bareIp = extractBareIp(remote);

    try {
      await invoke('add_ip_to_mikrotik_list', {
        listName,
        ip: bareIp,
        comment: process.name,
        timeout: mikrotikConfig?.default_timeout ?? null,
      });
      showFeedback(remote, `Added ${bareIp} → ${listName}`);
    } catch (err: any) {
      showFeedback(remote, String(err?.message || err), true, 3500);
    }
  };

  const handleRemoveFromMikroTik = async (remote: string, e: React.MouseEvent) => {
    e.stopPropagation();
    const bareIp = extractBareIp(remote);

    try {
      const removedCount = await invoke<number>('remove_ip_from_mikrotik_list', {
        listName: null,
        ip: bareIp,
      });
      showFeedback(
        remote,
        removedCount > 0
          ? `Removed ${bareIp} (${removedCount})`
          : `${bareIp} not found in router`,
        removedCount === 0
      );
    } catch (err: any) {
      showFeedback(remote, String(err?.message || err), true, 3500);
    }
  };

  const renderRouteBadge = () => {
    switch (process.route_type) {
      case 'MT_VPN':
        return (
          <span
            className="px-1.5 py-0.5 text-[0.625rem] font-mono font-semibold uppercase rounded bg-[var(--accent-tint-strong)] text-[var(--accent)] border border-[var(--accent-border)] flex-shrink-0"
            title="MikroTik VPN address list"
          >
            MT-VPN
          </span>
        );
      case 'MT_DIR':
        return (
          <span
            className="px-1.5 py-0.5 text-[0.625rem] font-mono font-medium uppercase rounded bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] border border-[var(--border-default)] flex-shrink-0"
            title="MikroTik Direct address list"
          >
            MT-Direct
          </span>
        );
      case 'VPN':
        return (
          <span className="px-1.5 py-0.5 text-[0.625rem] font-mono font-semibold uppercase rounded bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-border)] flex-shrink-0">
            VPN
          </span>
        );
      case 'DIRECT':
        return (
          <span className="px-1.5 py-0.5 text-[0.625rem] font-mono font-medium uppercase rounded bg-[var(--bg-surface-alt)] text-[var(--text-muted)] border border-[var(--border-subtle)] flex-shrink-0">
            Direct
          </span>
        );
      case 'HYBRID':
        return (
          <span className="px-1.5 py-0.5 text-[0.625rem] font-mono font-semibold uppercase rounded bg-[var(--hybrid-tint)] text-[var(--hybrid)] border border-[var(--hybrid-border)] flex-shrink-0">
            Hybrid
          </span>
        );
      case 'IDLE':
        return (
          <span className="px-1.5 py-0.5 text-[0.625rem] font-mono font-medium uppercase rounded bg-[var(--bg-surface-alt)] text-[var(--text-faint)] border border-[var(--border-subtle)] flex-shrink-0">
            Idle
          </span>
        );
      default:
        return null;
    }
  };

  return (
    <div
      data-row-key={process.name}
      className={`transition-colors duration-150 ${
        isExpanded
          ? 'relative z-10 -mt-px bg-[var(--bg-surface-elevated)] border-l-[3px] border-l-[var(--accent)] border-y border-[var(--accent-border)] shadow-sm'
          : 'border-b border-[var(--border-subtle)] last:border-b-0 border-l-[3px] border-l-transparent'
      }`}
    >
      {/* Main Row */}
      <div
        onClick={() => onToggleExpand(process.name)}
        className={`px-3.5 py-2.5 flex items-center justify-between gap-3 cursor-pointer select-none transition-colors duration-150 ${
          isExpanded ? 'bg-[var(--accent-tint)]' : 'hover:bg-[var(--bg-hover)]'
        }`}
      >
        {/* Left: Icon + Name + Route Badge */}
        <div className="flex items-center gap-2.5 min-w-0 flex-1">
          <div
            className={`w-5 h-5 rounded-md flex items-center justify-center overflow-hidden flex-shrink-0 bg-[var(--bg-canvas)] border transition-colors ${
              isExpanded ? 'border-[var(--accent-border)]' : 'border-[var(--border-subtle)]'
            }`}
          >
            {process.icon_base64 ? (
              <img
                src={process.icon_base64}
                alt=""
                className="w-4 h-4 object-contain"
                loading="lazy"
              />
            ) : (
              <Server className="w-3.5 h-3.5 text-[var(--text-muted)]" />
            )}
          </div>

          <div className="flex items-center gap-2 min-w-0">
            <span
              className={`text-[0.8125rem] truncate font-sans tracking-tight transition-colors ${
                isExpanded || isTrafficActive
                  ? 'text-[var(--text-primary)] font-semibold'
                  : 'text-[var(--text-secondary)] font-medium'
              }`}
              title={`${process.name} (PID ${process.pid})`}
            >
              {process.name}
            </span>
            {renderRouteBadge()}
          </div>
        </div>

        {/* Right: Speeds + Session Total + Chevron */}
        <div className="flex items-center gap-2.5 flex-shrink-0 text-right">
          <div className="flex flex-col items-end leading-tight font-mono tabular-nums">
            <div className="flex items-center gap-2.5 text-xs font-semibold">
              <span
                className={
                  process.download_speed > 100
                    ? 'text-[var(--accent)]'
                    : 'text-[var(--text-muted)] font-normal'
                }
                title={`Download: ${formatSpeed(process.download_speed)}`}
              >
                ↓ {formatSpeed(process.download_speed)}
              </span>
              <span
                className={
                  process.upload_speed > 100
                    ? 'text-[var(--upload-color)]'
                    : 'text-[var(--text-faint)] font-normal'
                }
                title={`Upload: ${formatSpeed(process.upload_speed)}`}
              >
                ↑ {formatSpeed(process.upload_speed)}
              </span>
            </div>
            <span className="text-[0.6875rem] text-[var(--text-muted)] mt-0.5">
              {formatBytes(totalSession)}
            </span>
          </div>

          <div
            className={`w-5 h-5 rounded-md flex items-center justify-center flex-shrink-0 transition-colors duration-150 ${
              isExpanded
                ? 'bg-[var(--accent-tint-strong)] text-[var(--accent)] border border-[var(--accent-border)]'
                : 'text-[var(--text-muted)]'
            }`}
          >
            <ChevronDown
              className={`w-3.5 h-3.5 transition-transform duration-200 ${
                isExpanded ? 'rotate-0 text-[var(--accent)]' : '-rotate-90 text-[var(--text-muted)]'
              }`}
            />
          </div>
        </div>
      </div>

      {/* Expandable Socket Drawer */}
      <div className={`drawer-collapse ${isExpanded ? 'is-open' : ''}`}>
        <div className="drawer-collapse-inner">
          {shouldRenderDrawer && (
            <div className="bg-[var(--bg-canvas)] px-3.5 py-3 border-t border-[var(--border-default)] space-y-2.5">
              {/* Metadata Bar */}
              <div className="flex items-center justify-between text-[0.6875rem] font-mono">
                <span className="text-[var(--text-muted)]">
                  PID <span className="text-[var(--text-primary)] font-semibold">{process.pid}</span>{' '}
                  · <span className="text-[var(--text-primary)]">{process.active_sockets}</span>{' '}
                  socket{process.active_sockets !== 1 ? 's' : ''}
                </span>
                <span className="text-[0.65625rem] font-sans font-medium text-[var(--text-secondary)]">
                  {process.route_type === 'MT_VPN'
                    ? 'MikroTik VPN'
                    : process.route_type === 'MT_DIR'
                    ? 'MikroTik Direct'
                    : process.route_type === 'VPN'
                    ? 'VPN Tunneled'
                    : process.route_type === 'HYBRID'
                    ? 'Hybrid Route'
                    : 'Direct Route'}
                </span>
              </div>

              {/* Executable Path */}
              {process.exe_path && (
                <div
                  className="text-[0.65625rem] font-mono text-[var(--text-muted)] truncate bg-[var(--bg-surface)] px-2.5 py-1.5 rounded-md border border-[var(--border-subtle)]"
                  title={process.exe_path}
                >
                  {process.exe_path}
                </div>
              )}

              {/* MikroTik & Traffic Control Card */}
              <div className="p-2.5 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-default)] space-y-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5 min-w-0">
                    <Router className="w-3.5 h-3.5 text-[var(--accent)] flex-shrink-0" />
                    <span className="text-[0.71875rem] font-sans font-medium text-[var(--text-primary)] truncate">
                      Auto-sync to MikroTik
                    </span>
                    {autoSyncEnabled && (
                      <span
                        className="px-1.5 py-0.5 rounded text-[0.59375rem] font-mono font-semibold uppercase bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-border)] flex-shrink-0"
                        title={`Auto-sync → ${autoSyncList}`}
                      >
                        Sync
                      </span>
                    )}
                    {!mikrotikEnabled && (
                      <span className="text-[0.625rem] text-[var(--text-faint)] font-sans flex-shrink-0">
                        (Router off)
                      </span>
                    )}
                  </div>

                  <div className="flex items-center gap-2 flex-shrink-0">
                    <button
                      type="button"
                      onClick={handleManualPurgeRouterEntries}
                      disabled={cleaningUp || !mikrotikEnabled}
                      className="px-2 py-0.5 rounded-md bg-[var(--danger-tint)] border border-[var(--danger-border)] text-[var(--danger)] hover:opacity-85 disabled:opacity-40 flex items-center gap-1 text-[0.65625rem] font-sans font-medium transition-opacity"
                      title="Remove synced entries for this app from router"
                    >
                      <Trash2 className="w-3 h-3" />
                      <span>{cleaningUp ? 'Purging...' : 'Purge'}</span>
                    </button>

                    <button
                      type="button"
                      onClick={handleToggleAutoSync}
                      className={`w-8 h-[1.125rem] flex items-center rounded-full p-0.5 transition-all duration-150 ${
                        autoSyncEnabled
                          ? 'bg-[var(--accent)] justify-end'
                          : 'bg-[var(--bg-active-pill)] border border-[var(--border-default)] justify-start'
                      }`}
                      title="Auto-dispatch remote IPs to MikroTik"
                    >
                      <span className="w-3.5 h-3.5 rounded-full bg-[var(--bg-surface)] shadow-sm transition-transform duration-150" />
                    </button>
                  </div>
                </div>

                {autoSyncEnabled && (
                  <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-[var(--border-subtle)] text-[0.6875rem] font-mono animate-fadeIn">
                    <div className="flex items-center gap-2">
                      <span className="text-[var(--text-muted)] font-sans">List</span>
                      <select
                        value={autoSyncList}
                        onChange={handleTargetListChange}
                        className="bg-[var(--bg-canvas)] border border-[var(--border-default)] rounded-md px-2 py-1 text-[var(--text-primary)] font-mono text-[0.6875rem] focus:outline-none focus:border-[var(--accent)]"
                      >
                        {availableLists.map((l) => (
                          <option key={l} value={l}>
                            {l}
                          </option>
                        ))}
                      </select>
                    </div>

                    <label className="flex items-center gap-1.5 cursor-pointer select-none font-sans text-[var(--text-secondary)] hover:text-[var(--text-primary)] text-[0.6875rem]">
                      <input
                        type="checkbox"
                        checked={cleanupOnExit}
                        onChange={handleToggleCleanupOnExit}
                        className="rounded border-[var(--border-default)] accent-[var(--accent)]"
                      />
                      <span>Clean on exit</span>
                    </label>
                  </div>
                )}

                <div className="flex items-center justify-between pt-2 border-t border-[var(--border-subtle)] text-[0.6875rem]">
                  <span className="text-[var(--text-secondary)] font-sans font-medium flex items-center gap-1.5">
                    <span>Sockets</span>
                    <span className="text-[var(--text-muted)] font-mono">
                      ({displayedEndpoints.length})
                    </span>
                  </span>

                  <button
                    type="button"
                    onClick={() => setShowLiveTraffic((prev) => !prev)}
                    className={`flex items-center gap-1.5 px-2 py-1 rounded-md text-[0.65625rem] font-sans font-medium transition-all duration-150 ${
                      showLiveTraffic
                        ? 'bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-border)]'
                        : 'bg-[var(--bg-canvas)] text-[var(--text-muted)] hover:text-[var(--text-primary)] border border-[var(--border-default)]'
                    }`}
                    title="Show per-endpoint bandwidth"
                  >
                    <Activity className="w-3 h-3" />
                    <span>Live traffic</span>
                  </button>
                </div>
              </div>

              {/* Global Feedback */}
              {mtFeedback && mtFeedback.remote === '__global__' && (
                <div
                  className={`px-2.5 py-1.5 rounded-md text-[0.6875rem] font-mono flex items-center gap-1.5 border animate-fadeIn ${
                    mtFeedback.isError
                      ? 'bg-[var(--danger-tint)] border-[var(--danger-border)] text-[var(--danger)]'
                      : 'bg-[var(--success-tint)] border-[var(--success-border)] text-[var(--success)]'
                  }`}
                >
                  {mtFeedback.isError ? (
                    <AlertCircle className="w-3.5 h-3.5 flex-shrink-0" />
                  ) : (
                    <Check className="w-3.5 h-3.5 flex-shrink-0" />
                  )}
                  <span className="truncate">{mtFeedback.message}</span>
                </div>
              )}

              {/* Socket Endpoints */}
              <div className="space-y-1.5">
                {displayedEndpoints.length === 0 ? (
                  <div className="text-[0.6875rem] text-[var(--text-muted)] italic py-1">
                    No active sockets.
                  </div>
                ) : (
                  displayedEndpoints.map((ep) => {
                    const isCopied = copiedIp === ep.remote;
                    const isMtMenuOpen = activeMtMenuRemote === ep.remote;
                    const feedback = mtFeedback?.remote === ep.remote ? mtFeedback : null;
                    const isClosed = ep.state === 'CLOSED';
                    const isLocalOrWildcard =
                      ep.protocol === 'UDP' ||
                      ep.remote.startsWith('udp://') ||
                      ep.remote.startsWith('0.0.0.0') ||
                      ep.remote.startsWith('[::]') ||
                      ep.remote.startsWith('127.');
                    const hasTrafficData =
                      !ep.is_estimated ||
                      ep.download_speed > 0 ||
                      ep.upload_speed > 0 ||
                      ep.total_bytes > 0;

                    return (
                      <div
                        key={ep.remote}
                        className="flex flex-col rounded-lg bg-[var(--bg-surface)] border border-[var(--border-default)] hover:border-[var(--border-hover)] transition-colors duration-150"
                      >
                        <div
                          onClick={(e) => handleCopyIp(ep.remote, e)}
                          className="flex items-center justify-between text-[0.6875rem] font-mono py-1.5 px-2.5 cursor-pointer group gap-2"
                          title="Copy endpoint"
                        >
                          <div className="flex items-center gap-2 min-w-0 flex-1">
                            <span
                              className={`w-1.5 h-1.5 rounded-full flex-shrink-0 ${
                                isClosed
                                  ? 'bg-[var(--text-faint)]'
                                  : ep.is_vpn
                                  ? 'bg-[var(--accent)]'
                                  : 'bg-[var(--text-muted)]'
                              }`}
                            />
                            <span
                              className={`truncate ${
                                isClosed
                                  ? 'text-[var(--text-muted)]'
                                  : ep.is_vpn
                                  ? 'text-[var(--accent)] font-medium'
                                  : 'text-[var(--text-primary)]'
                              } group-hover:underline`}
                            >
                              {ep.remote}
                            </span>

                            {isCopied ? (
                              <span className="text-[var(--accent)] text-[0.625rem] flex items-center gap-0.5 font-sans px-1.5 py-0.5 rounded bg-[var(--accent-tint)] border border-[var(--accent-border)] flex-shrink-0 animate-fadeIn">
                                <Check className="w-2.5 h-2.5" /> Copied
                              </span>
                            ) : (
                              <Copy className="w-3 h-3 text-[var(--text-faint)] opacity-0 group-hover:opacity-100 transition-opacity flex-shrink-0" />
                            )}
                          </div>

                          <div className="flex items-center gap-1.5 flex-shrink-0">
                            {!isLocalOrWildcard && (
                              <div className="flex items-center gap-1 no-drag">
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    if (!mikrotikEnabled) {
                                      showFeedback(
                                        ep.remote,
                                        'Enable MikroTik in router settings first',
                                        true
                                      );
                                      return;
                                    }
                                    setActiveMtMenuRemote(isMtMenuOpen ? null : ep.remote);
                                  }}
                                  title="Add IP to MikroTik list"
                                  className="flex items-center gap-0.5 px-1.5 py-0.5 bg-[var(--accent-tint)] hover:bg-[var(--accent-tint-strong)] border border-[var(--accent-border)] text-[var(--accent)] rounded text-[0.59375rem] font-sans font-semibold transition-colors"
                                >
                                  <Plus className="w-2.5 h-2.5" />
                                  <span>MT</span>
                                </button>

                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    if (!mikrotikEnabled) {
                                      showFeedback(
                                        ep.remote,
                                        'Enable MikroTik in router settings first',
                                        true
                                      );
                                      return;
                                    }
                                    handleRemoveFromMikroTik(ep.remote, e);
                                  }}
                                  title="Remove IP from MikroTik lists"
                                  className="flex items-center gap-0.5 px-1.5 py-0.5 bg-[var(--danger-tint)] hover:opacity-85 border border-[var(--danger-border)] text-[var(--danger)] rounded text-[0.59375rem] font-sans font-semibold transition-opacity"
                                >
                                  <Minus className="w-2.5 h-2.5" />
                                  <span>MT</span>
                                </button>
                              </div>
                            )}

                            {ep.protocol === 'UDP' && (
                              <span className="px-1.5 py-0.5 rounded text-[0.59375rem] font-medium uppercase bg-[var(--bg-surface-alt)] text-[var(--text-faint)] border border-[var(--border-subtle)]">
                                UDP
                              </span>
                            )}

                            <span
                              className={`px-1.5 py-0.5 rounded text-[0.59375rem] font-semibold uppercase ${
                                ep.is_vpn
                                  ? 'bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-border)]'
                                  : 'bg-[var(--bg-surface-alt)] text-[var(--text-muted)] border border-[var(--border-subtle)]'
                              }`}
                            >
                              {ep.is_vpn ? 'VPN' : 'DIR'}
                            </span>
                          </div>
                        </div>

                        {/* Per-IP Live Traffic */}
                        {showLiveTraffic && (
                          <div className="px-2.5 py-1.5 bg-[var(--bg-surface-alt)] border-t border-[var(--border-subtle)] flex items-center justify-between text-[0.65625rem] font-mono tabular-nums animate-fadeIn">
                            {isClosed ? (
                              <span className="text-[var(--text-muted)] italic">Closed</span>
                            ) : hasTrafficData ? (
                              <div className="flex items-center gap-2.5">
                                {ep.is_estimated && (
                                  <span
                                    className="text-[var(--text-faint)] text-[0.59375rem]"
                                    title="Estimated (elevate to Admin for exact EStats)"
                                  >
                                    ~est
                                  </span>
                                )}
                                <span
                                  className={
                                    ep.download_speed > 100
                                      ? 'text-[var(--accent)] font-semibold'
                                      : 'text-[var(--text-muted)]'
                                  }
                                >
                                  ↓ {formatSpeed(ep.download_speed)}
                                </span>
                                <span
                                  className={
                                    ep.upload_speed > 100
                                      ? 'text-[var(--upload-color)] font-semibold'
                                      : 'text-[var(--text-faint)]'
                                  }
                                >
                                  ↑ {formatSpeed(ep.upload_speed)}
                                </span>
                              </div>
                            ) : (
                              <span className="text-[var(--text-muted)] font-sans text-[0.65625rem]">
                                {!isElevated ? 'Admin needed for EStats' : 'Idle (0 B/s)'}
                              </span>
                            )}

                            <span className="text-[var(--text-muted)]">
                              Total{' '}
                              <span className="text-[var(--text-primary)] font-medium">
                                {formatBytes(ep.total_bytes || 0)}
                              </span>
                            </span>
                          </div>
                        )}

                        {/* Endpoint Feedback */}
                        {feedback && (
                          <div
                            className={`px-2.5 py-1.5 text-[0.65625rem] font-mono flex items-center gap-1.5 border-t animate-fadeIn ${
                              feedback.isError
                                ? 'bg-[var(--danger-tint)] border-[var(--danger-border)] text-[var(--danger)]'
                                : 'bg-[var(--success-tint)] border-[var(--success-border)] text-[var(--success)]'
                            }`}
                          >
                            {feedback.isError ? (
                              <AlertCircle className="w-3 h-3 flex-shrink-0" />
                            ) : (
                              <Check className="w-3 h-3 flex-shrink-0" />
                            )}
                            <span className="truncate">{feedback.message}</span>
                          </div>
                        )}

                        {/* Inline MikroTik List Picker */}
                        {isMtMenuOpen && (
                          <div
                            onClick={(e) => e.stopPropagation()}
                            className="px-2.5 py-2 bg-[var(--bg-surface-alt)] border-t border-[var(--border-subtle)] rounded-b-lg flex flex-wrap items-center gap-1.5 text-[0.65625rem] font-mono animate-fadeIn"
                          >
                            <div className="flex items-center gap-1 text-[var(--text-muted)] mr-0.5 font-sans">
                              <Router className="w-3 h-3 text-[var(--accent)]" />
                              <span>Add to:</span>
                            </div>
                            {availableLists.map((list) => (
                              <button
                                key={list}
                                type="button"
                                onClick={(e) => handleAddToMikroTik(list, ep.remote, e)}
                                className="px-2 py-0.5 bg-[var(--bg-surface)] hover:bg-[var(--accent-tint)] border border-[var(--border-default)] hover:border-[var(--accent-border)] text-[var(--text-primary)] hover:text-[var(--accent)] rounded-md transition-colors"
                              >
                                +{list}
                              </button>
                            ))}
                          </div>
                        )}
                      </div>
                    );
                  })
                )}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
});
