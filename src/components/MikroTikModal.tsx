import React, { useState, useEffect, useRef, useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  Router,
  X,
  Check,
  AlertCircle,
  RefreshCw,
  Shield,
  Server,
  ArrowRight,
  Plus,
  Star,
  Clock,
  Tag,
} from 'lucide-react';
import { MikroTikConfig, MikroTikStatus } from '../types';

interface MikroTikModalProps {
  isOpen: boolean;
  onClose: () => void;
  onConfigSaved?: () => void;
}

const DEFAULT_CUSTOM_LISTS = ['Bypass-VPN', 'Tunnel-VPN', 'Iran-Direct', 'Gaming-Proxy'];

export const MikroTikModal: React.FC<MikroTikModalProps> = ({
  isOpen,
  onClose,
  onConfigSaved,
}) => {
  const [config, setConfig] = useState<MikroTikConfig>({
    enabled: false,
    host: '192.168.88.1',
    port: 80,
    use_ssl: false,
    username: 'admin',
    password: '',
    wan_interface: 'ether1',
    vpn_address_lists: ['vpn_traffic', 'unblock_list'],
    direct_address_lists: ['iran_ips', 'bypass_list'],
    custom_address_lists: DEFAULT_CUSTOM_LISTS,
    default_target_list: 'Bypass-VPN',
    default_timeout: '02:00:00',
  });

  const [portInput, setPortInput] = useState('80');
  const [newTagInput, setNewTagInput] = useState('');
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [testStatus, setTestStatus] = useState<MikroTikStatus | null>(null);
  const [discoveredInterfaces, setDiscoveredInterfaces] = useState<string[]>([]);
  const [fetchingInterfaces, setFetchingInterfaces] = useState(false);
  const [ifaceError, setIfaceError] = useState<string | null>(null);

  // Smooth open/close transition state
  const [mounted, setMounted] = useState(isOpen);
  const [closing, setClosing] = useState(false);
  const closeTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (closeTimerRef.current) {
      window.clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
    if (isOpen) {
      setMounted(true);
      setClosing(false);
    } else if (mounted) {
      setClosing(true);
      closeTimerRef.current = window.setTimeout(() => {
        setMounted(false);
        setClosing(false);
      }, 150);
    }
    return () => {
      if (closeTimerRef.current) window.clearTimeout(closeTimerRef.current);
    };
  }, [isOpen, mounted]);

  // Escape key closes modal
  useEffect(() => {
    if (!isOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isOpen, onClose]);

  // Load saved configuration on open
  useEffect(() => {
    if (!isOpen) return;
    setLoading(true);
    setTestStatus(null);
    setSaveError(null);
    setIfaceError(null);
    setDiscoveredInterfaces([]);

    invoke<MikroTikConfig>('get_mikrotik_config')
      .then((cfg) => {
        if (cfg) {
          const lists =
            cfg.custom_address_lists && cfg.custom_address_lists.length > 0
              ? cfg.custom_address_lists
              : DEFAULT_CUSTOM_LISTS;
          const resolvedPort = cfg.port || (cfg.use_ssl ? 443 : 80);
          setConfig({
            ...cfg,
            port: resolvedPort,
            custom_address_lists: lists,
            default_target_list: cfg.default_target_list || lists[0] || 'Bypass-VPN',
            default_timeout: cfg.default_timeout ?? '02:00:00',
          });
          setPortInput(String(resolvedPort));
        }
      })
      .catch((err) => {
        console.error('Failed to load MikroTik config:', err);
        setSaveError('Failed to load saved settings.');
      })
      .finally(() => setLoading(false));
  }, [isOpen]);

  const buildSanitizedConfig = useCallback((): MikroTikConfig => {
    const parsedPort = parseInt(portInput, 10);
    const validPort =
      Number.isFinite(parsedPort) && parsedPort >= 1 && parsedPort <= 65535
        ? parsedPort
        : config.use_ssl
        ? 443
        : 80;
    return {
      ...config,
      host: config.host.trim(),
      port: validPort,
      username: config.username.trim() || 'admin',
      wan_interface: config.wan_interface.trim() || 'ether1',
    };
  }, [config, portInput]);

  if (!mounted) return null;

  const handleAddCustomList = () => {
    const trimmed = newTagInput.trim();
    if (!trimmed) return;
    if (config.custom_address_lists.some((l) => l.toLowerCase() === trimmed.toLowerCase())) {
      setNewTagInput('');
      return;
    }
    const updated = [...config.custom_address_lists, trimmed];
    const lower = trimmed.toLowerCase();
    setConfig((prev) => ({
      ...prev,
      custom_address_lists: updated,
      default_target_list: prev.default_target_list || trimmed,
      vpn_address_lists:
        lower.includes('vpn') || lower.includes('tunnel') || lower.includes('proxy')
          ? [...prev.vpn_address_lists, trimmed]
          : prev.vpn_address_lists,
      direct_address_lists:
        lower.includes('direct') || lower.includes('bypass') || lower.includes('iran')
          ? [...prev.direct_address_lists, trimmed]
          : prev.direct_address_lists,
    }));
    setNewTagInput('');
  };

  const handleRemoveCustomList = (listToRemove: string) => {
    const updated = config.custom_address_lists.filter((l) => l !== listToRemove);
    let nextDefault = config.default_target_list;
    if (config.default_target_list === listToRemove) {
      nextDefault = updated[0] || '';
    }
    setConfig((prev) => ({
      ...prev,
      custom_address_lists: updated,
      default_target_list: nextDefault,
      vpn_address_lists: prev.vpn_address_lists.filter((l) => l !== listToRemove),
      direct_address_lists: prev.direct_address_lists.filter((l) => l !== listToRemove),
    }));
  };

  const handleTestConnection = async () => {
    const sanitized = buildSanitizedConfig();
    setPortInput(String(sanitized.port));
    try {
      setLoading(true);
      setTestStatus(null);
      setIfaceError(null);
      const res = await invoke<MikroTikStatus>('test_mikrotik_connection', {
        config: sanitized,
      });

      setTestStatus(res);
      if (res.interfaces && res.interfaces.length > 0) {
        setDiscoveredInterfaces(res.interfaces);
        if (!res.interfaces.includes(sanitized.wan_interface)) {
          setConfig((prev) => ({ ...prev, wan_interface: res.interfaces[0] }));
        }
      }
    } catch (err: any) {
      setTestStatus({
        connected: false,
        interfaces: [],
        error: String(err?.message || err),
      });
    } finally {
      setLoading(false);
    }
  };

  const handleFetchInterfaces = async () => {
    const sanitized = buildSanitizedConfig();
    try {
      setFetchingInterfaces(true);
      setIfaceError(null);
      const ifaces = await invoke<string[]>('get_mikrotik_interfaces', {
        config: sanitized,
      });
      if (ifaces && ifaces.length > 0) {
        setDiscoveredInterfaces(ifaces);
        if (!ifaces.includes(sanitized.wan_interface)) {
          setConfig((prev) => ({ ...prev, wan_interface: ifaces[0] }));
        }
      } else {
        setIfaceError('No interfaces found.');
      }
    } catch (err: any) {
      setIfaceError(String(err?.message || err));
    } finally {
      setFetchingInterfaces(false);
    }
  };

  const handleSave = async () => {
    const sanitized = buildSanitizedConfig();
    try {
      setSaving(true);
      setSaveError(null);
      await invoke('save_mikrotik_config', { config: sanitized });
      onConfigSaved?.();
      onClose();
    } catch (err: any) {
      console.error('Failed to save MikroTik config:', err);
      setSaveError(String(err?.message || err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      onClick={onClose}
      className={`fixed inset-0 z-50 bg-[var(--backdrop)] backdrop-blur-sm flex items-center justify-center p-4 select-none ${
        closing ? 'animate-fadeOut' : 'animate-fadeIn'
      }`}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className={`bg-[var(--bg-base)] border border-[var(--border-default)] rounded-xl shadow-[var(--modal-shadow)] w-full max-w-[min(26.25rem,calc(100vw-2rem))] max-h-[86vh] flex flex-col overflow-hidden text-[var(--text-primary)] ${
          closing ? 'animate-modalOut' : 'animate-modalIn'
        }`}
      >
        {/* Header */}
        <div className="px-4 py-3 bg-[var(--bg-canvas)] border-b border-[var(--border-default)] flex items-center justify-between flex-shrink-0">
          <div className="flex items-center gap-2.5">
            <div className="w-7 h-7 rounded-lg bg-[var(--accent-tint)] border border-[var(--accent-border)] flex items-center justify-center">
              <Router className="w-4 h-4 text-[var(--accent)]" />
            </div>
            <div className="flex items-center gap-2">
              <h2 className="font-sans font-semibold text-[0.84375rem] tracking-tight text-[var(--text-primary)]">
                MikroTik RouterOS
              </h2>
              <span className="text-[0.625rem] font-mono px-1.5 py-0.5 bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-border)] rounded font-medium">
                v7 REST
              </span>
            </div>
          </div>

          <button
            type="button"
            onClick={onClose}
            className="w-6 h-6 flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] rounded-md transition-colors"
            title="Close"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="p-4 space-y-3.5 overflow-y-auto flex-1 min-h-0 text-xs font-sans">
          {/* Master Enable Toggle */}
          <div className="p-3 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-default)] flex items-center justify-between gap-3">
            <div className="flex items-center gap-2.5 min-w-0">
              <span
                className={`w-2 h-2 rounded-full flex-shrink-0 ${
                  config.enabled
                    ? 'bg-[var(--accent)] shadow-[var(--accent-glow)]'
                    : 'bg-[var(--text-faint)]'
                }`}
              />
              <div className="flex flex-col min-w-0">
                <span className="font-semibold text-[var(--text-primary)] text-xs truncate">
                  Gateway Engine
                </span>
                <span className="text-[0.6875rem] text-[var(--text-muted)]">
                  WAN telemetry & live split-routing
                </span>
              </div>
            </div>

            <button
              type="button"
              onClick={() => setConfig((p) => ({ ...p, enabled: !p.enabled }))}
              className={`w-9 h-5 flex items-center rounded-full p-0.5 flex-shrink-0 transition-all duration-150 ${
                config.enabled
                  ? 'bg-[var(--accent)] justify-end'
                  : 'bg-[var(--bg-active-pill)] border border-[var(--border-default)] justify-start'
              }`}
            >
              <span className="w-4 h-4 rounded-full bg-[var(--bg-surface)] shadow-sm transition-transform" />
            </button>
          </div>

          {/* Host & Port */}
          <div className="space-y-2">
            <div className="grid grid-cols-3 gap-2.5">
              <div className="col-span-2">
                <label className="text-[0.6875rem] text-[var(--text-secondary)] font-medium block mb-1">
                  Router IP / Host
                </label>
                <input
                  type="text"
                  value={config.host}
                  onChange={(e) => setConfig((p) => ({ ...p, host: e.target.value }))}
                  placeholder="192.168.88.1"
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] placeholder-[var(--text-faint)] font-mono text-xs focus:outline-none focus:border-[var(--accent)] transition-colors"
                />
              </div>

              <div>
                <label className="text-[0.6875rem] text-[var(--text-secondary)] font-medium block mb-1">
                  Port
                </label>
                <input
                  type="text"
                  inputMode="numeric"
                  value={portInput}
                  onChange={(e) => {
                    const digits = e.target.value.replace(/[^\d]/g, '').slice(0, 5);
                    setPortInput(digits);
                  }}
                  onBlur={() => {
                    const n = parseInt(portInput, 10);
                    if (!Number.isFinite(n) || n < 1 || n > 65535) {
                      setPortInput(String(config.use_ssl ? 443 : 80));
                    }
                  }}
                  placeholder="80"
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] placeholder-[var(--text-faint)] font-mono text-xs focus:outline-none focus:border-[var(--accent)] transition-colors"
                />
              </div>
            </div>

            <label className="flex items-center gap-2 cursor-pointer select-none text-[0.6875rem] text-[var(--text-secondary)] hover:text-[var(--text-primary)]">
              <input
                type="checkbox"
                checked={config.use_ssl}
                onChange={(e) => {
                  const useSsl = e.target.checked;
                  const currentPort = parseInt(portInput, 10);
                  let nextPort = portInput;
                  if (useSsl && currentPort === 80) nextPort = '443';
                  else if (!useSsl && currentPort === 443) nextPort = '80';
                  setPortInput(nextPort);
                  setConfig((p) => ({
                    ...p,
                    use_ssl: useSsl,
                    port: parseInt(nextPort, 10) || (useSsl ? 443 : 80),
                  }));
                }}
                className="rounded border-[var(--border-default)] accent-[var(--accent)]"
              />
              <Shield className="w-3.5 h-3.5 text-[var(--accent)] flex-shrink-0" />
              <span>Use HTTPS (accepts self-signed certificates)</span>
            </label>
          </div>

          {/* Credentials */}
          <div className="grid grid-cols-2 gap-2.5">
            <div>
              <label className="text-[0.6875rem] text-[var(--text-secondary)] font-medium block mb-1">
                Username
              </label>
              <input
                type="text"
                value={config.username}
                onChange={(e) => setConfig((p) => ({ ...p, username: e.target.value }))}
                placeholder="admin"
                className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] placeholder-[var(--text-faint)] font-mono text-xs focus:outline-none focus:border-[var(--accent)] transition-colors"
              />
            </div>

            <div>
              <label className="text-[0.6875rem] text-[var(--text-secondary)] font-medium block mb-1">
                Password
              </label>
              <input
                type="password"
                value={config.password}
                onChange={(e) => setConfig((p) => ({ ...p, password: e.target.value }))}
                placeholder="••••••••"
                className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] placeholder-[var(--text-faint)] font-mono text-xs focus:outline-none focus:border-[var(--accent)] transition-colors"
              />
            </div>
          </div>

          {/* WAN Interface */}
          <div>
            <div className="flex items-center justify-between mb-1">
              <label className="text-[0.6875rem] text-[var(--text-secondary)] font-medium">
                WAN Interface
              </label>
              <button
                type="button"
                onClick={handleFetchInterfaces}
                disabled={fetchingInterfaces}
                className="text-[0.6875rem] text-[var(--accent)] hover:underline flex items-center gap-1"
              >
                <RefreshCw className={`w-3 h-3 ${fetchingInterfaces ? 'animate-spin' : ''}`} />
                <span>Scan</span>
              </button>
            </div>

            {discoveredInterfaces.length > 0 ? (
              <select
                value={config.wan_interface}
                onChange={(e) => setConfig((p) => ({ ...p, wan_interface: e.target.value }))}
                className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] font-mono text-xs focus:outline-none focus:border-[var(--accent)]"
              >
                {discoveredInterfaces.map((iface) => (
                  <option key={iface} value={iface}>
                    {iface}
                  </option>
                ))}
              </select>
            ) : (
              <input
                type="text"
                value={config.wan_interface}
                onChange={(e) => setConfig((p) => ({ ...p, wan_interface: e.target.value }))}
                placeholder="ether1 or pppoe-out1"
                className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] placeholder-[var(--text-faint)] font-mono text-xs focus:outline-none focus:border-[var(--accent)] transition-colors"
              />
            )}

            {ifaceError && (
              <p className="mt-1 text-[0.65625rem] font-mono text-[var(--danger)] truncate">
                {ifaceError}
              </p>
            )}
          </div>

          {/* Address Lists Manager */}
          <div className="space-y-2 pt-2 border-t border-[var(--border-subtle)]">
            <div className="flex items-center justify-between">
              <label className="text-[0.6875rem] text-[var(--text-secondary)] font-medium flex items-center gap-1.5">
                <Tag className="w-3 h-3 text-[var(--accent)]" />
                <span>Address Lists</span>
              </label>
              <span className="text-[0.65625rem] text-[var(--text-muted)] font-mono">
                {config.custom_address_lists.length} lists
              </span>
            </div>

            <div className="bg-[var(--bg-canvas)] border border-[var(--border-default)] rounded-lg p-2 min-h-[3.125rem] flex flex-wrap gap-1.5 items-center">
              {config.custom_address_lists.map((listName) => {
                const isDefault = config.default_target_list === listName;
                return (
                  <span
                    key={listName}
                    onClick={() => setConfig((p) => ({ ...p, default_target_list: listName }))}
                    title="Click to set as default target list"
                    className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-md text-[0.6875rem] font-mono border cursor-pointer transition-colors ${
                      isDefault
                        ? 'bg-[var(--accent-tint)] border-[var(--accent-border)] text-[var(--accent)]'
                        : 'bg-[var(--bg-surface)] border-[var(--border-default)] text-[var(--text-secondary)] hover:border-[var(--border-hover)]'
                    }`}
                  >
                    {isDefault && <Star className="w-2.5 h-2.5 fill-current" />}
                    <span>{listName}</span>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        handleRemoveCustomList(listName);
                      }}
                      className="text-[var(--text-faint)] hover:text-[var(--danger)] transition-colors ml-0.5"
                      title="Remove list"
                    >
                      <X className="w-3 h-3" />
                    </button>
                  </span>
                );
              })}

              {config.custom_address_lists.length === 0 && (
                <span className="text-[0.6875rem] text-[var(--text-muted)] italic">
                  No lists configured.
                </span>
              )}
            </div>

            <div className="flex items-center gap-1.5">
              <input
                type="text"
                value={newTagInput}
                onChange={(e) => setNewTagInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    handleAddCustomList();
                  }
                }}
                placeholder="Add list name..."
                className="flex-1 min-w-0 bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] placeholder-[var(--text-faint)] font-mono text-xs focus:outline-none focus:border-[var(--accent)]"
              />
              <button
                type="button"
                onClick={handleAddCustomList}
                className="px-3 py-1.5 bg-[var(--bg-surface)] hover:bg-[var(--accent-tint)] border border-[var(--border-default)] hover:border-[var(--accent-border)] text-[var(--accent)] rounded-lg text-[0.6875rem] font-medium flex items-center gap-1 transition-colors flex-shrink-0"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>Add</span>
              </button>
            </div>

            <div className="grid grid-cols-2 gap-2.5 pt-1">
              <div>
                <label className="text-[0.6875rem] text-[var(--text-secondary)] font-medium block mb-1 flex items-center gap-1">
                  <Star className="w-3 h-3 text-[var(--accent)]" />
                  <span>Default List</span>
                </label>
                <select
                  value={config.default_target_list}
                  onChange={(e) =>
                    setConfig((p) => ({ ...p, default_target_list: e.target.value }))
                  }
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] font-mono text-[0.6875rem] focus:outline-none focus:border-[var(--accent)]"
                >
                  {config.custom_address_lists.map((list) => (
                    <option key={list} value={list}>
                      {list}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label className="text-[0.6875rem] text-[var(--text-secondary)] font-medium block mb-1 flex items-center gap-1">
                  <Clock className="w-3 h-3 text-[var(--accent)]" />
                  <span>Entry TTL</span>
                </label>
                <input
                  type="text"
                  value={config.default_timeout ?? ''}
                  onChange={(e) =>
                    setConfig((p) => ({ ...p, default_timeout: e.target.value || null }))
                  }
                  placeholder="02:00:00"
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg px-2.5 py-1.5 text-[var(--text-primary)] placeholder-[var(--text-faint)] font-mono text-[0.6875rem] focus:outline-none focus:border-[var(--accent)]"
                />
              </div>
            </div>
          </div>

          {/* Test Connection */}
          <div className="pt-1">
            <button
              type="button"
              onClick={handleTestConnection}
              disabled={loading}
              className="w-full py-2 px-3 bg-[var(--bg-surface)] hover:bg-[var(--bg-hover)] border border-[var(--border-default)] hover:border-[var(--accent-border)] text-[var(--text-primary)] rounded-lg font-medium text-xs flex items-center justify-center gap-2 transition-colors active:scale-[0.99]"
            >
              {loading ? (
                <>
                  <RefreshCw className="w-3.5 h-3.5 animate-spin text-[var(--accent)]" />
                  <span>Testing connection...</span>
                </>
              ) : (
                <>
                  <Server className="w-3.5 h-3.5 text-[var(--accent)]" />
                  <span>Test Connection</span>
                </>
              )}
            </button>

            {testStatus && (
              <div
                className={`mt-2.5 p-2.5 rounded-lg border text-[0.6875rem] font-mono animate-fadeIn ${
                  testStatus.connected
                    ? 'bg-[var(--success-tint)] border-[var(--success-border)] text-[var(--success)]'
                    : 'bg-[var(--danger-tint)] border-[var(--danger-border)] text-[var(--danger)]'
                }`}
              >
                {testStatus.connected ? (
                  <div className="space-y-0.5">
                    <div className="flex items-center gap-1.5 font-semibold">
                      <Check className="w-3.5 h-3.5" />
                      <span>Connected: {testStatus.identity || 'MikroTik'}</span>
                    </div>
                    <div className="opacity-85 text-[0.65625rem]">
                      RouterOS {testStatus.version} · {testStatus.board_name} ·{' '}
                      {testStatus.interfaces.length} interfaces
                    </div>
                  </div>
                ) : (
                  <div className="flex items-start gap-1.5">
                    <AlertCircle className="w-3.5 h-3.5 flex-shrink-0 mt-0.5" />
                    <span className="break-words">{testStatus.error || 'Connection failed'}</span>
                  </div>
                )}
              </div>
            )}

            {saveError && (
              <div className="mt-2.5 p-2.5 rounded-lg border bg-[var(--danger-tint)] border-[var(--danger-border)] text-[var(--danger)] text-[0.6875rem] font-mono flex items-start gap-1.5 animate-fadeIn">
                <AlertCircle className="w-3.5 h-3.5 flex-shrink-0 mt-0.5" />
                <span className="break-words">{saveError}</span>
              </div>
            )}
          </div>
        </div>

        {/* Footer */}
        <div className="px-4 py-3 bg-[var(--bg-canvas)] border-t border-[var(--border-default)] flex items-center justify-between flex-shrink-0">
          <button
            type="button"
            onClick={onClose}
            className="text-xs text-[var(--text-muted)] hover:text-[var(--text-primary)] px-2 py-1 rounded-md transition-colors"
          >
            Cancel
          </button>

          <button
            type="button"
            onClick={handleSave}
            disabled={saving}
            className="px-3.5 py-1.5 bg-[var(--accent)] hover:opacity-90 text-[var(--on-accent)] font-semibold text-xs rounded-lg transition-all flex items-center gap-1.5 active:scale-95"
          >
            <span>{saving ? 'Saving...' : 'Save'}</span>
            {!saving && <ArrowRight className="w-3.5 h-3.5" />}
          </button>
        </div>
      </div>
    </div>
  );
};
