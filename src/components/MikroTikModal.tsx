import React, { useState, useEffect } from 'react';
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
    custom_address_lists: ['Bypass-VPN', 'Tunnel-VPN', 'Iran-Direct', 'Gaming-Proxy'],
    default_target_list: 'Bypass-VPN',
    default_timeout: '02:00:00',
  });

  const [newTagInput, setNewTagInput] = useState('');
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [testStatus, setTestStatus] = useState<MikroTikStatus | null>(null);
  const [discoveredInterfaces, setDiscoveredInterfaces] = useState<string[]>([]);
  const [fetchingInterfaces, setFetchingInterfaces] = useState(false);

  // Load existing configuration from Rust backend
  useEffect(() => {
    if (isOpen) {
      setLoading(true);
      setTestStatus(null);
      setSaveError(null);
      invoke<MikroTikConfig>('get_mikrotik_config')
        .then((cfg) => {
          if (cfg) {
            setConfig({
              ...cfg,
              custom_address_lists:
                cfg.custom_address_lists && cfg.custom_address_lists.length > 0
                  ? cfg.custom_address_lists
                  : ['Bypass-VPN', 'Tunnel-VPN', 'Iran-Direct', 'Gaming-Proxy'],
              default_target_list: cfg.default_target_list || 'Bypass-VPN',
              default_timeout: cfg.default_timeout ?? '02:00:00',
            });
          }
        })
        .catch((err) => {
          console.error('Failed to load MikroTik config:', err);
          setSaveError('Failed to load saved configuration.');
        })
        .finally(() => setLoading(false));
    }
  }, [isOpen]);

  if (!isOpen) return null;

  const handleAddCustomList = () => {
    const trimmed = newTagInput.trim();
    if (!trimmed) return;
    if (config.custom_address_lists.some((l) => l.toLowerCase() === trimmed.toLowerCase())) {
      setNewTagInput('');
      return;
    }
    const updated = [...config.custom_address_lists, trimmed];
    setConfig((prev) => ({
      ...prev,
      custom_address_lists: updated,
      // Auto-categorize if name implies VPN or Direct
      vpn_address_lists:
        trimmed.toLowerCase().includes('vpn') || trimmed.toLowerCase().includes('tunnel') || trimmed.toLowerCase().includes('proxy')
          ? [...prev.vpn_address_lists, trimmed]
          : prev.vpn_address_lists,
      direct_address_lists:
        trimmed.toLowerCase().includes('direct') || trimmed.toLowerCase().includes('bypass') || trimmed.toLowerCase().includes('iran')
          ? [...prev.direct_address_lists, trimmed]
          : prev.direct_address_lists,
    }));
    setNewTagInput('');
  };

  const handleRemoveCustomList = (listToRemove: string) => {
    const updated = config.custom_address_lists.filter((l) => l !== listToRemove);
    let nextDefault = config.default_target_list;
    if (config.default_target_list === listToRemove) {
      nextDefault = updated[0] || 'Bypass-VPN';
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
    try {
      setLoading(true);
      setTestStatus(null);
      const res = await invoke<MikroTikStatus>('test_mikrotik_connection', {
        config,
      });

      setTestStatus(res);
      if (res.interfaces && res.interfaces.length > 0) {
        setDiscoveredInterfaces(res.interfaces);
        if (!res.interfaces.includes(config.wan_interface)) {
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
    try {
      setFetchingInterfaces(true);
      const ifaces = await invoke<string[]>('get_mikrotik_interfaces');
      if (ifaces && ifaces.length > 0) {
        setDiscoveredInterfaces(ifaces);
      }
    } catch (err) {
      console.warn('Failed to fetch interfaces:', err);
    } finally {
      setFetchingInterfaces(false);
    }
  };

  const handleSave = async () => {
    try {
      setSaving(true);
      setSaveError(null);
      await invoke('save_mikrotik_config', { config });
      if (onConfigSaved) onConfigSaved();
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
      className="fixed inset-0 z-50 bg-black/75 backdrop-blur-sm flex items-center justify-center p-3.5 select-none animate-fadeIn"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="bg-obsidian-900/95 border border-white/[0.08] backdrop-blur-md rounded-xl shadow-2xl w-full max-w-sm flex flex-col overflow-hidden text-slate-200 animate-modalIn"
      >
        {/* Modal Header */}
        <div className="px-4 py-3 bg-obsidian-850 border-b border-white/[0.05] flex items-center justify-between">
          <div className="flex items-center gap-2">
            <div className="w-6 h-6 rounded-md bg-cyan-electric/15 border border-cyan-electric/30 flex items-center justify-center">
              <Router className="w-3.5 h-3.5 text-cyan-neon" />
            </div>
            <div>
              <h2 className="font-sans font-bold text-xs tracking-tight text-slate-100 flex items-center gap-1.5">
                <span>MikroTik RouterOS</span>
                <span className="text-[9px] font-mono px-1 py-[0.5px] bg-cyan-electric/20 text-cyan-neon rounded font-semibold">
                  v7 REST
                </span>
              </h2>
            </div>
          </div>

          <button
            onClick={onClose}
            className="w-5 h-5 flex items-center justify-center text-slate-400 hover:text-slate-100 hover:bg-white/[0.06] rounded transition-colors"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* Modal Body */}
        <div className="p-3.5 space-y-3 overflow-y-auto max-h-[75vh] text-[11px] font-sans">
          {/* Master Enable Toggle */}
          <div className="p-2 rounded-lg bg-obsidian-800 border border-white/[0.04] flex items-center justify-between">
            <div className="flex items-center gap-2">
              <span
                className={`w-2 h-2 rounded-full ${
                  config.enabled ? 'bg-cyan-neon shadow-[0_0_6px_rgba(56,189,248,0.8)]' : 'bg-slate-600'
                }`}
              />
              <div className="flex flex-col">
                <span className="font-semibold text-slate-200 text-xs">RouterOS Gateway Engine</span>
                <span className="text-[10px] text-slate-400">Real-time WAN telemetry & live split-routing</span>
              </div>
            </div>

            <button
              type="button"
              onClick={() => setConfig((p) => ({ ...p, enabled: !p.enabled }))}
              className={`w-9 h-5 flex items-center rounded-full p-0.5 transition-colors ${
                config.enabled ? 'bg-cyan-neon justify-end' : 'bg-obsidian-700 justify-start'
              }`}
            >
              <span className="w-4 h-4 rounded-full bg-obsidian-950 shadow-md transform transition-transform" />
            </button>
          </div>

          {/* Connection Parameters: Host, Port, SSL */}
          <div className="space-y-2">
            <div className="grid grid-cols-3 gap-2">
              <div className="col-span-2">
                <label className="text-[10px] text-slate-400 font-medium block mb-1">Router IP / Host</label>
                <input
                  type="text"
                  value={config.host}
                  onChange={(e) => setConfig((p) => ({ ...p, host: e.target.value }))}
                  placeholder="192.168.88.1"
                  className="w-full bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[11px] focus:outline-none focus:border-cyan-neon/40"
                />
              </div>

              <div>
                <label className="text-[10px] text-slate-400 font-medium block mb-1">Port</label>
                <input
                  type="number"
                  value={config.port}
                  onChange={(e) => setConfig((p) => ({ ...p, port: parseInt(e.target.value, 10) || 80 }))}
                  placeholder="80"
                  className="w-full bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[11px] focus:outline-none focus:border-cyan-neon/40"
                />
              </div>
            </div>

            {/* SSL Toggle */}
            <label className="flex items-center gap-2 cursor-pointer select-none text-[10px] text-slate-400 hover:text-slate-200">
              <input
                type="checkbox"
                checked={config.use_ssl}
                onChange={(e) => {
                  const useSsl = e.target.checked;
                  setConfig((p) => ({
                    ...p,
                    use_ssl: useSsl,
                    port: useSsl && p.port === 80 ? 443 : !useSsl && p.port === 443 ? 80 : p.port,
                  }));
                }}
                className="rounded bg-obsidian-800 border-white/[0.1] text-cyan-neon focus:ring-0"
              />
              <Shield className="w-3 h-3 text-cyan-neon/70" />
              <span>Use HTTPS / SSL (port 443 with self-signed certificate)</span>
            </label>
          </div>

          {/* Credentials: Username & Password */}
          <div className="grid grid-cols-2 gap-2">
            <div>
              <label className="text-[10px] text-slate-400 font-medium block mb-1">Username</label>
              <input
                type="text"
                value={config.username}
                onChange={(e) => setConfig((p) => ({ ...p, username: e.target.value }))}
                placeholder="admin"
                className="w-full bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[11px] focus:outline-none focus:border-cyan-neon/40"
              />
            </div>

            <div>
              <label className="text-[10px] text-slate-400 font-medium block mb-1">Password</label>
              <input
                type="password"
                value={config.password}
                onChange={(e) => setConfig((p) => ({ ...p, password: e.target.value }))}
                placeholder="••••••••"
                className="w-full bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[11px] focus:outline-none focus:border-cyan-neon/40"
              />
            </div>
          </div>

          {/* WAN Interface Selector */}
          <div>
            <div className="flex items-center justify-between mb-1">
              <label className="text-[10px] text-slate-400 font-medium">WAN Interface</label>
              <button
                type="button"
                onClick={handleFetchInterfaces}
                disabled={fetchingInterfaces}
                className="text-[9px] text-cyan-neon hover:underline flex items-center gap-0.5"
              >
                <RefreshCw className={`w-2.5 h-2.5 ${fetchingInterfaces ? 'animate-spin' : ''}`} />
                <span>Scan interfaces</span>
              </button>
            </div>

            {discoveredInterfaces.length > 0 ? (
              <select
                value={config.wan_interface}
                onChange={(e) => setConfig((p) => ({ ...p, wan_interface: e.target.value }))}
                className="w-full bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[11px] focus:outline-none focus:border-cyan-neon/40"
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
                className="w-full bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[11px] focus:outline-none focus:border-cyan-neon/40"
              />
            )}
          </div>

          {/* Dynamic Custom Address Lists Manager (Tag/Chip Input) */}
          <div className="space-y-2 pt-1 border-t border-white/[0.04]">
            <div className="flex items-center justify-between">
              <label className="text-[10px] text-slate-400 font-medium flex items-center gap-1">
                <Tag className="w-3 h-3 text-cyan-neon" />
                <span>Custom Address Lists Manager</span>
              </label>
              <span className="text-[9px] text-slate-500 font-mono">
                {config.custom_address_lists.length} lists
              </span>
            </div>

            {/* Chips Box */}
            <div className="bg-obsidian-850 border border-white/[0.05] rounded-lg p-2 min-h-[52px] flex flex-wrap gap-1.5 items-center">
              {config.custom_address_lists.map((listName) => {
                const isDefault = config.default_target_list === listName;
                return (
                  <span
                    key={listName}
                    className={`inline-flex items-center gap-1 px-2 py-0.5 rounded text-[10px] font-mono border transition-all ${
                      isDefault
                        ? 'bg-cyan-electric/20 border-cyan-neon/50 text-cyan-neon shadow-[0_0_6px_rgba(56,189,248,0.25)]'
                        : 'bg-obsidian-800 border-white/[0.08] text-slate-300 hover:border-white/[0.2]'
                    }`}
                  >
                    {isDefault && <Star className="w-2.5 h-2.5 fill-cyan-neon text-cyan-neon" />}
                    <span>{listName}</span>
                    <button
                      type="button"
                      onClick={() => handleRemoveCustomList(listName)}
                      className="text-slate-500 hover:text-rose-400 transition-colors ml-0.5"
                      title="Remove list"
                    >
                      <X className="w-2.5 h-2.5" />
                    </button>
                  </span>
                );
              })}

              {config.custom_address_lists.length === 0 && (
                <span className="text-[10px] text-slate-500 italic">No custom lists defined yet.</span>
              )}
            </div>

            {/* Add Tag Input */}
            <div className="flex items-center gap-1">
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
                placeholder="New list name (e.g. Gaming-Proxy)..."
                className="flex-1 bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[11px] focus:outline-none focus:border-cyan-neon/40"
              />
              <button
                type="button"
                onClick={handleAddCustomList}
                className="px-2.5 py-1 bg-obsidian-800 hover:bg-cyan-electric/20 border border-white/[0.08] hover:border-cyan-neon/40 text-cyan-neon rounded text-[10px] font-medium flex items-center gap-1 transition-all"
              >
                <Plus className="w-3 h-3" />
                <span>Add</span>
              </button>
            </div>

            {/* Default Target List & Default TTL */}
            <div className="grid grid-cols-2 gap-2 pt-1">
              <div>
                <label className="text-[10px] text-slate-400 font-medium block mb-1 flex items-center gap-1">
                  <Star className="w-2.5 h-2.5 text-cyan-neon" />
                  <span>Default Target List</span>
                </label>
                <select
                  value={config.default_target_list}
                  onChange={(e) => setConfig((p) => ({ ...p, default_target_list: e.target.value }))}
                  className="w-full bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[10px] focus:outline-none focus:border-cyan-neon/40"
                >
                  {config.custom_address_lists.map((list) => (
                    <option key={list} value={list}>
                      {list}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label className="text-[10px] text-slate-400 font-medium block mb-1 flex items-center gap-1">
                  <Clock className="w-2.5 h-2.5 text-cyan-neon" />
                  <span>RouterOS Native TTL</span>
                </label>
                <input
                  type="text"
                  value={config.default_timeout ?? ''}
                  onChange={(e) => setConfig((p) => ({ ...p, default_timeout: e.target.value || null }))}
                  placeholder="02:00:00 (or blank)"
                  className="w-full bg-obsidian-800 border border-white/[0.06] rounded px-2 py-1 text-slate-200 font-mono text-[10px] focus:outline-none focus:border-cyan-neon/40"
                />
              </div>
            </div>
            <span className="text-[9px] text-slate-500 block">
              RouterOS automatically purges expired IPs after TTL (e.g. 02:00:00 = 2 hours, 1d = 1 day).
            </span>
          </div>

          {/* Test Connection Button & Result Box */}
          <div className="pt-2">
            <button
              type="button"
              onClick={handleTestConnection}
              disabled={loading}
              className="w-full py-1.5 px-3 bg-obsidian-800 hover:bg-obsidian-750 border border-white/[0.08] hover:border-cyan-neon/40 text-slate-200 rounded font-medium text-[11px] flex items-center justify-center gap-1.5 transition-all shadow-sm"
            >
              {loading ? (
                <>
                  <RefreshCw className="w-3 h-3 animate-spin text-cyan-neon" />
                  <span>Connecting to RouterOS...</span>
                </>
              ) : (
                <>
                  <Server className="w-3 h-3 text-cyan-neon" />
                  <span>Test Connection</span>
                </>
              )}
            </button>

            {testStatus && (
              <div
                className={`mt-2 p-2 rounded border text-[10px] font-mono ${
                  testStatus.connected
                    ? 'bg-emerald-950/40 border-emerald-500/30 text-emerald-300'
                    : 'bg-rose-950/40 border-rose-500/30 text-rose-300'
                }`}
              >
                {testStatus.connected ? (
                  <div className="space-y-0.5">
                    <div className="flex items-center gap-1 font-bold">
                      <Check className="w-3 h-3 text-emerald-400" />
                      <span>Connected: {testStatus.identity || 'MikroTik'}</span>
                    </div>
                    <div className="text-emerald-400/80 text-[9px]">
                      RouterOS {testStatus.version} • {testStatus.board_name} • {testStatus.interfaces.length} ifaces
                    </div>
                  </div>
                ) : (
                  <div className="flex items-start gap-1">
                    <AlertCircle className="w-3 h-3 text-rose-400 flex-shrink-0 mt-0.5" />
                    <span className="break-words">{testStatus.error || 'Connection timed out'}</span>
                  </div>
                )}
              </div>
            )}
            {saveError && (
              <div className="mt-2 p-2 rounded border bg-rose-950/40 border-rose-500/30 text-rose-300 text-[10px] font-mono flex items-start gap-1">
                <AlertCircle className="w-3 h-3 text-rose-400 flex-shrink-0 mt-0.5" />
                <span className="break-words">{saveError}</span>
              </div>
            )}
          </div>
        </div>

        {/* Modal Footer */}
        <div className="px-4 py-3 bg-obsidian-850 border-t border-white/[0.05] flex items-center justify-between">
          <button
            type="button"
            onClick={onClose}
            className="text-xs text-slate-400 hover:text-slate-200 transition-colors"
          >
            Cancel
          </button>

          <button
            type="button"
            onClick={handleSave}
            disabled={saving}
            className="px-3 py-1.5 bg-cyan-electric hover:bg-cyan-neon text-obsidian-950 font-bold text-xs rounded transition-all flex items-center gap-1 shadow-sm shadow-cyan-neon/20"
          >
            {saving ? (
              <span>Saving...</span>
            ) : (
              <>
                <span>Save & Apply</span>
                <ArrowRight className="w-3 h-3" />
              </>
            )}
          </button>
        </div>
      </div>
    </div>
  );
};
