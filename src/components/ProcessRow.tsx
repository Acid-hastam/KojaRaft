import React, { useState, useEffect, useRef } from 'react';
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
  onToggleExpand: () => void;
  mikrotikConfig?: MikroTikConfig | null;
  isElevated?: boolean;
  onRuleSaved?: () => void;
}

export const ProcessRow: React.FC<ProcessRowProps> = ({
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

  // Per-app Auto-Sync rule state
  const appKey = process.name.toLowerCase();
  const existingRule = mikrotikConfig?.auto_sync_rules?.[appKey];
  const defaultTargetList = mikrotikConfig?.default_target_list || 'Bypass-VPN';

  const [autoSyncEnabled, setAutoSyncEnabled] = useState(existingRule?.enabled ?? false);
  const [autoSyncList, setAutoSyncList] = useState(
    existingRule?.target_list || defaultTargetList
  );
  const [cleanupOnExit, setCleanupOnExit] = useState(existingRule?.cleanup_on_exit ?? false);
  const [cleaningUp, setCleaningUp] = useState(false);

  // Per-app Live IP traffic display toggle
  const [showLiveTraffic, setShowLiveTraffic] = useState(false);

  const feedbackTimerRef = useRef<number | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (feedbackTimerRef.current) window.clearTimeout(feedbackTimerRef.current);
      if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  // Sync state if external config updates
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

  const availableLists =
    mikrotikConfig?.custom_address_lists && mikrotikConfig.custom_address_lists.length > 0
      ? mikrotikConfig.custom_address_lists
      : ['Bypass-VPN', 'Tunnel-VPN', 'Iran-Direct', 'Gaming-Proxy'];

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
      if (onRuleSaved) onRuleSaved();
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
          ? `Purged ${deletedCount} router entries for ${process.name}`
          : `No entries found for ${process.name}`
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
    const bareIp = remote.includes(':') ? remote.split(':')[0] : remote;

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
    const bareIp = remote.includes(':') ? remote.split(':')[0] : remote;

    try {
      const removedCount = await invoke<number>('remove_ip_from_mikrotik_list', {
        listName: null,
        ip: bareIp,
      });
      showFeedback(
        remote,
        removedCount > 0
          ? `Removed ${bareIp} (${removedCount} ${removedCount === 1 ? 'entry' : 'entries'})`
          : `${bareIp} not found in router`,
        removedCount === 0
      );
    } catch (err: any) {
      showFeedback(remote, String(err?.message || err), true, 3500);
    }
  };

  return (
    <div className="border-b border-white/[0.04] last:border-b-0 hover:bg-white/[0.02] transition-colors">
      {/* Main Collapsed Row: Ultra-clean (Icon, Name, Route Badge, Speeds/Total, Chevron) */}
      <div
        onClick={onToggleExpand}
        className="px-3.5 py-2 flex items-center justify-between gap-2.5 cursor-pointer select-none"
      >
        {/* Left: Icon (18x18px) + Name + Route Badge */}
        <div className="flex items-center gap-2.5 min-w-0 flex-1">
          <div className="w-[18px] h-[18px] rounded flex items-center justify-center overflow-hidden flex-shrink-0 bg-obsidian-750">
            {process.icon_base64 ? (
              <img
                src={process.icon_base64}
                alt={process.name}
                className="w-[18px] h-[18px] object-contain"
                loading="lazy"
              />
            ) : (
              <Server className="w-3.5 h-3.5 text-slate-400" />
            )}
          </div>

          <div className="flex items-center gap-2 min-w-0">
            <span
              className={`text-xs font-medium truncate font-sans tracking-tight ${
                isTrafficActive ? 'text-slate-100 font-semibold' : 'text-slate-300'
              }`}
              title={`${process.name} (PID: ${process.pid})`}
            >
              {process.name}
            </span>

            {process.route_type === 'MT_VPN' && (
              <span
                className="px-1.5 py-[1px] text-[8px] font-mono font-bold uppercase rounded bg-cyan-electric/25 text-cyan-neon border border-cyan-neon/60 shadow-[0_0_8px_rgba(56,189,248,0.28)] flex-shrink-0 transition-all"
                title="MikroTik RouterOS VPN Address List"
              >
                MT-VPN
              </span>
            )}
            {process.route_type === 'MT_DIR' && (
              <span
                className="px-1.5 py-[1px] text-[8px] font-mono font-medium uppercase rounded bg-obsidian-750 text-slate-300 border border-white/[0.08] flex-shrink-0"
                title="MikroTik RouterOS Direct Address List"
              >
                MT-DIR
              </span>
            )}
            {process.route_type === 'VPN' && (
              <span className="px-1.5 py-[1px] text-[8px] font-mono font-bold uppercase rounded bg-cyan-electric/15 text-cyan-neon border border-cyan-electric/30 flex-shrink-0">
                VPN
              </span>
            )}
            {process.route_type === 'DIRECT' && (
              <span className="px-1.5 py-[1px] text-[8px] font-mono font-medium uppercase rounded bg-white/[0.04] text-slate-400 border border-white/[0.05] flex-shrink-0">
                DIR
              </span>
            )}
            {process.route_type === 'HYBRID' && (
              <span className="px-1.5 py-[1px] text-[8px] font-mono font-medium uppercase rounded bg-teal-500/15 text-teal-300 border border-teal-500/30 flex-shrink-0">
                HYB
              </span>
            )}
          </div>
        </div>

        {/* Right: Live Download (cyan) & Upload (teal) + Total Session underneath + Aligned Chevron */}
        <div className="flex items-center gap-2 flex-shrink-0 text-right">
          <div className="flex flex-col items-end leading-tight font-mono tabular-nums">
            <div className="flex items-center gap-2 text-xs font-semibold">
              <span
                className={process.download_speed > 100 ? 'text-cyan-neon font-bold' : 'text-slate-400'}
                title={`Download: ${formatSpeed(process.download_speed)}`}
              >
                ↓ {formatSpeed(process.download_speed)}
              </span>
              <span
                className={process.upload_speed > 100 ? 'text-teal-400 font-bold' : 'text-slate-500'}
                title={`Upload: ${formatSpeed(process.upload_speed)}`}
              >
                ↑ {formatSpeed(process.upload_speed)}
              </span>
            </div>
            <span className="text-[10px] text-slate-400 mt-0.5">
              {formatBytes(totalSession)}
            </span>
          </div>

          <div className="w-4 h-7 flex items-center justify-center text-slate-400 flex-shrink-0">
            <ChevronDown
              className={`w-3.5 h-3.5 transition-transform duration-200 ${
                isExpanded ? 'rotate-0 text-cyan-neon' : '-rotate-90 text-slate-400'
              }`}
            />
          </div>
        </div>
      </div>

      {/* Expanded Endpoint Drawer with GPU-friendly CSS Grid Collapse Transition */}
      <div className={`drawer-collapse ${isExpanded ? 'is-open' : ''}`}>
        <div className="drawer-collapse-inner">
          {isExpanded && (
            <div className="bg-obsidian-950/85 px-3.5 py-2.5 border-t border-white/[0.04] space-y-2.5 animate-drawerIn">
              {/* Metadata Bar */}
              <div className="flex items-center justify-between text-[10px] font-mono">
                <span className="text-slate-400">
                  PID <span className="text-slate-200 font-semibold">{process.pid}</span> •{' '}
                  <span className="text-slate-200">{process.active_sockets}</span> active socket
                  {process.active_sockets !== 1 ? 's' : ''}
                </span>
                <span
                  className={`px-1.5 py-0.5 rounded text-[8px] font-bold uppercase tracking-wider ${
                    process.route_type === 'MT_VPN'
                      ? 'bg-cyan-electric/25 text-cyan-neon border border-cyan-neon/60 shadow-[0_0_8px_rgba(56,189,248,0.25)]'
                      : process.route_type === 'MT_DIR'
                      ? 'bg-white/[0.08] text-slate-200 border border-white/[0.1]'
                      : process.route_type === 'VPN'
                      ? 'bg-cyan-electric/20 text-cyan-neon border border-cyan-electric/30'
                      : process.route_type === 'HYBRID'
                      ? 'bg-teal-500/20 text-teal-300 border border-teal-500/30'
                      : 'bg-white/[0.05] text-slate-400 border border-white/[0.05]'
                  }`}
                >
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

              {/* Clean path display */}
              {process.exe_path && (
                <div
                  className="text-[9px] font-mono text-slate-400 truncate bg-obsidian-900/60 px-2 py-1 rounded border border-white/[0.03]"
                  title={process.exe_path}
                >
                  {process.exe_path}
                </div>
              )}

              {/* Compact Control Strip: Auto-Sync + Target List + Auto-Cleanup + Live IP Traffic */}
              <div className="p-2.5 rounded-lg bg-obsidian-900/90 border border-white/[0.05] space-y-2">
                {/* Top Control Row: Auto-Sync Toggle & [SYNC] Badge */}
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5">
                    <Router className="w-3.5 h-3.5 text-cyan-neon" />
                    <span className="text-[10px] font-sans font-semibold text-slate-200">
                      Auto-Sync IPs to MikroTik
                    </span>
                    {autoSyncEnabled && (
                      <span
                        className="px-1.5 py-[1px] rounded text-[8px] font-mono font-bold uppercase bg-cyan-electric/20 text-cyan-neon border border-cyan-neon/50 shadow-[0_0_8px_rgba(56,189,248,0.28)] animate-pulse"
                        title={`Auto-Sync active → ${autoSyncList}`}
                      >
                        SYNC
                      </span>
                    )}
                  </div>

                  <button
                    type="button"
                    onClick={handleToggleAutoSync}
                    className={`w-8 h-4 flex items-center rounded-full p-0.5 transition-all duration-150 ${
                      autoSyncEnabled
                        ? 'bg-cyan-neon justify-end shadow-[0_0_8px_rgba(56,189,248,0.4)]'
                        : 'bg-obsidian-750 border border-white/[0.08] justify-start'
                    }`}
                    title="Automatically dispatch established remote IPs to MikroTik RouterOS"
                  >
                    <span className="w-3 h-3 rounded-full bg-obsidian-950 shadow-sm transition-transform duration-150" />
                  </button>
                </div>

                {/* Auto-Sync Details when ON */}
                {autoSyncEnabled && (
                  <div className="space-y-2 pt-1.5 border-t border-white/[0.04] text-[10px] font-mono animate-fadeIn">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-slate-400">Target List:</span>
                      <select
                        value={autoSyncList}
                        onChange={handleTargetListChange}
                        className="bg-obsidian-800 border border-white/[0.08] rounded px-2 py-0.5 text-slate-200 font-mono text-[10px] focus:outline-none focus:border-cyan-neon/40"
                      >
                        {availableLists.map((l) => (
                          <option key={l} value={l}>
                            {l}
                          </option>
                        ))}
                      </select>
                    </div>

                    <div className="flex items-center justify-between gap-2">
                      <label className="flex items-center gap-1.5 cursor-pointer select-none text-slate-300 hover:text-white text-[9px]">
                        <input
                          type="checkbox"
                          checked={cleanupOnExit}
                          onChange={handleToggleCleanupOnExit}
                          className="rounded bg-obsidian-800 border-white/[0.15] text-cyan-neon focus:ring-0"
                        />
                        <span>On-App-Exit Auto Cleanup</span>
                      </label>

                      <button
                        type="button"
                        onClick={handleManualPurgeRouterEntries}
                        disabled={cleaningUp}
                        className="text-rose-400 hover:text-rose-300 hover:underline flex items-center gap-1 text-[9px] transition-colors"
                        title="Purge all entries added for this app from RouterOS"
                      >
                        <Trash2 className="w-2.5 h-2.5" />
                        <span>{cleaningUp ? 'Purging...' : 'Purge from router'}</span>
                      </button>
                    </div>
                  </div>
                )}

                {/* Bottom Control Row: Active Sockets Header + Show Live IP Traffic Toggle */}
                <div className="flex items-center justify-between pt-1.5 border-t border-white/[0.04] text-[10px]">
                  <span className="text-slate-400 font-sans font-semibold flex items-center gap-1.5">
                    <span>Socket Endpoints</span>
                    <span className="text-slate-500 font-mono text-[9px]">
                      ({process.top_endpoints.length})
                    </span>
                  </span>

                  <button
                    type="button"
                    onClick={() => setShowLiveTraffic((prev) => !prev)}
                    className={`flex items-center gap-1.5 px-2 py-0.5 rounded text-[9px] font-sans transition-all duration-150 ${
                      showLiveTraffic
                        ? 'bg-cyan-electric/20 text-cyan-neon border border-cyan-electric/40 shadow-[0_0_8px_rgba(56,189,248,0.18)]'
                        : 'bg-obsidian-800 text-slate-400 hover:text-slate-200 border border-white/[0.06]'
                    }`}
                    title="Toggle live download, upload, and session bytes for each IP"
                  >
                    <Activity className="w-2.5 h-2.5" />
                    <span>Show Live IP Traffic</span>
                    <span
                      className={`w-1.5 h-1.5 rounded-full transition-colors ${
                        showLiveTraffic ? 'bg-cyan-neon shadow-[0_0_4px_#38bdf8]' : 'bg-slate-600'
                      }`}
                    />
                  </button>
                </div>
              </div>

              {/* Global feedback message across drawer */}
              {mtFeedback && mtFeedback.remote === '__global__' && (
                <div
                  className={`px-2.5 py-1 rounded text-[9px] font-mono flex items-center gap-1.5 border animate-fadeIn ${
                    mtFeedback.isError
                      ? 'bg-rose-950/60 border-rose-500/30 text-rose-300'
                      : 'bg-emerald-950/60 border-emerald-500/30 text-emerald-300'
                  }`}
                >
                  {mtFeedback.isError ? (
                    <AlertCircle className="w-3 h-3 text-rose-400 flex-shrink-0" />
                  ) : (
                    <Check className="w-3 h-3 text-emerald-400 flex-shrink-0" />
                  )}
                  <span className="truncate">{mtFeedback.message}</span>
                </div>
              )}

              {/* Socket Endpoints List */}
              <div className="space-y-1.5">
                {process.top_endpoints.length === 0 ? (
                  <div className="text-[10px] text-slate-400 italic py-1">No active sockets.</div>
                ) : (
                  process.top_endpoints.map((ep) => {
                    const isCopied = copiedIp === ep.remote;
                    const isMtMenuOpen = activeMtMenuRemote === ep.remote;
                    const feedback = mtFeedback?.remote === ep.remote ? mtFeedback : null;
                    const isClosed = ep.state === 'CLOSED';
                    const hasTrafficData =
                      !ep.is_estimated ||
                      ep.download_speed > 0 ||
                      ep.upload_speed > 0 ||
                      ep.total_bytes > 0;

                    return (
                      <div
                        key={ep.remote}
                        className="flex flex-col rounded-md bg-obsidian-900/85 border border-white/[0.04] hover:border-cyan-neon/25 transition-all"
                      >
                        <div
                          onClick={(e) => handleCopyIp(ep.remote, e)}
                          className="flex items-center justify-between text-[10px] font-mono py-1.5 px-2.5 cursor-pointer group gap-2"
                          title="Click to copy IP address"
                        >
                          {/* Left: Status Dot + IP + Copied pill */}
                          <div className="flex items-center gap-2 min-w-0 flex-1">
                            <span
                              className={`w-1.5 h-1.5 rounded-full flex-shrink-0 ${
                                isClosed
                                  ? 'bg-slate-600'
                                  : ep.is_vpn
                                  ? 'bg-cyan-neon shadow-[0_0_6px_rgba(56,189,248,0.6)]'
                                  : 'bg-slate-400'
                              }`}
                            />
                            <span
                              className={`truncate ${
                                isClosed
                                  ? 'text-slate-500'
                                  : ep.is_vpn
                                  ? 'text-cyan-neon font-medium'
                                  : 'text-slate-200'
                              } group-hover:underline`}
                            >
                              {ep.remote}
                            </span>

                            {isCopied ? (
                              <span className="text-cyan-neon text-[9px] flex items-center gap-0.5 font-sans px-1.5 py-[0.5px] rounded bg-cyan-electric/15 border border-cyan-electric/30 flex-shrink-0 animate-fadeIn">
                                <Check className="w-2.5 h-2.5" /> Copied!
                              </span>
                            ) : (
                              <Copy className="w-2.5 h-2.5 text-slate-500 opacity-0 group-hover:opacity-100 transition-opacity flex-shrink-0" />
                            )}
                          </div>

                          {/* Right: [+ MT] / [- MT] actions + Route Tag */}
                          <div className="flex items-center gap-1.5 flex-shrink-0 text-[9px]">
                            <div className="flex items-center gap-1 no-drag">
                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  setActiveMtMenuRemote(isMtMenuOpen ? null : ep.remote);
                                }}
                                title="Add IP to MikroTik RouterOS list"
                                className="flex items-center gap-0.5 px-1.5 py-[1px] bg-cyan-electric/15 hover:bg-cyan-electric/30 border border-cyan-electric/30 text-cyan-neon rounded text-[8px] font-sans font-semibold transition-all"
                              >
                                <Plus className="w-2 h-2" />
                                <span>MT</span>
                              </button>

                              <button
                                type="button"
                                onClick={(e) => handleRemoveFromMikroTik(ep.remote, e)}
                                title="Remove this IP from all MikroTik address lists"
                                className="flex items-center gap-0.5 px-1.5 py-[1px] bg-rose-950/40 hover:bg-rose-900/60 border border-rose-500/30 text-rose-300 rounded text-[8px] font-sans font-semibold transition-all"
                              >
                                <Minus className="w-2 h-2" />
                                <span>MT</span>
                              </button>
                            </div>

                            <span
                              className={`px-1 py-[1px] rounded font-bold uppercase tracking-wide ${
                                ep.is_vpn
                                  ? 'bg-cyan-electric/20 text-cyan-neon border border-cyan-electric/30'
                                  : 'bg-white/[0.04] text-slate-400 border border-white/[0.05]'
                              }`}
                            >
                              {ep.is_vpn ? 'VPN' : 'DIR'}
                            </span>
                          </div>
                        </div>

                        {/* Dedicated Live IP Traffic Bar when toggled ON */}
                        {showLiveTraffic && (
                          <div className="px-2.5 py-1 bg-obsidian-950/60 border-t border-white/[0.03] flex items-center justify-between text-[9px] font-mono tabular-nums animate-fadeIn">
                            {isClosed ? (
                              <span className="text-slate-500 italic">Socket closed</span>
                            ) : hasTrafficData ? (
                              <div className="flex items-center gap-2.5">
                                {ep.is_estimated && (
                                  <span
                                    className="text-slate-500 text-[8px]"
                                    title="Estimated from interface delta (Run as Admin for exact per-socket EStats)"
                                  >
                                    ~est
                                  </span>
                                )}
                                <span
                                  className={
                                    ep.download_speed > 100
                                      ? 'text-cyan-neon font-semibold'
                                      : 'text-slate-400'
                                  }
                                >
                                  ↓ {formatSpeed(ep.download_speed)}
                                </span>
                                <span
                                  className={
                                    ep.upload_speed > 100
                                      ? 'text-teal-400 font-semibold'
                                      : 'text-slate-500'
                                  }
                                >
                                  ↑ {formatSpeed(ep.upload_speed)}
                                </span>
                              </div>
                            ) : (
                              <span className="text-slate-500">
                                {!isElevated ? 'N/A (Run as Admin for EStats)' : 'Idle (0 B/s)'}
                              </span>
                            )}

                            <span className="text-slate-400">
                              Total:{' '}
                              <span className="text-slate-200 font-medium">
                                {formatBytes(ep.total_bytes || 0)}
                              </span>
                            </span>
                          </div>
                        )}

                        {/* Inline Feedback Banner */}
                        {feedback && (
                          <div
                            className={`px-2.5 py-1 text-[9px] font-mono flex items-center gap-1.5 border-t animate-fadeIn ${
                              feedback.isError
                                ? 'bg-rose-950/60 border-rose-500/30 text-rose-300'
                                : 'bg-emerald-950/60 border-emerald-500/30 text-emerald-300'
                            }`}
                          >
                            {feedback.isError ? (
                              <AlertCircle className="w-2.5 h-2.5 text-rose-400 flex-shrink-0" />
                            ) : (
                              <Check className="w-2.5 h-2.5 text-emerald-400 flex-shrink-0" />
                            )}
                            <span className="truncate">{feedback.message}</span>
                          </div>
                        )}

                        {/* Inline MikroTik List Picker Drawer */}
                        {isMtMenuOpen && (
                          <div
                            onClick={(e) => e.stopPropagation()}
                            className="px-2.5 py-1.5 bg-obsidian-850 border-t border-white/[0.05] rounded-b flex flex-wrap items-center gap-1.5 text-[9px] font-mono animate-fadeIn"
                          >
                            <div className="flex items-center gap-1 text-slate-400 mr-0.5">
                              <Router className="w-2.5 h-2.5 text-cyan-neon" />
                              <span>Add to:</span>
                            </div>
                            {availableLists.map((list) => (
                              <button
                                key={list}
                                type="button"
                                onClick={(e) => handleAddToMikroTik(list, ep.remote, e)}
                                className="px-1.5 py-0.5 bg-obsidian-800 hover:bg-cyan-electric/20 border border-white/[0.06] hover:border-cyan-neon/40 text-slate-200 hover:text-cyan-neon rounded transition-colors"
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
};
