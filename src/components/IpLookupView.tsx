import React, { useState, useEffect, useCallback, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  ArrowLeft,
  Globe,
  RefreshCw,
  Search,
  Copy,
  Check,
  AlertCircle,
  Shield,
  Server,
  MapPin,
  Wifi,
} from 'lucide-react';
import { IpApiData, IpApiLookupPayload } from '../types';

interface IpLookupViewProps {
  onBack: () => void;
}

const ORDERED_IP_FIELDS: (keyof IpApiData)[] = [
  'query',
  'message',
  'status',
  'continent',
  'continentCode',
  'country',
  'countryCode',
  'region',
  'regionName',
  'city',
  'district',
  'zip',
  'lat',
  'lon',
  'timezone',
  'offset',
  'currency',
  'isp',
  'org',
  'as',
  'asname',
  'reverse',
  'mobile',
  'proxy',
  'hosting',
];

function orderIpApiFields(data: IpApiData): Record<string, unknown> {
  const ordered: Record<string, unknown> = {};
  for (const key of ORDERED_IP_FIELDS) {
    if (key in data && data[key] !== undefined) {
      ordered[key] = data[key];
    }
  }
  for (const [k, v] of Object.entries(data)) {
    if (!(k in ordered) && v !== undefined) {
      ordered[k] = v;
    }
  }
  return ordered;
}

function renderJsonLines(obj: unknown): React.ReactNode[] {
  const json = JSON.stringify(obj, null, 2);
  return json.split('\n').map((line, idx) => {
    const kvMatch = line.match(/^(\s*)"([^"]+)":\s*(.*)$/);
    if (!kvMatch) {
      return (
        <div key={idx} className="leading-[1.55] text-[var(--text-muted)]">
          {line}
        </div>
      );
    }

    const [, indent, key, rawVal] = kvMatch;
    const hasComma = rawVal.endsWith(',');
    const val = hasComma ? rawVal.slice(0, -1) : rawVal;

    let valClass = 'text-[var(--text-primary)]';
    if (val.startsWith('"')) {
      valClass = 'text-[var(--success)]';
    } else if (val === 'true' || val === 'false') {
      valClass = 'text-[var(--accent)]';
    } else if (val === 'null') {
      valClass = 'text-[var(--text-faint)]';
    } else if (/^-?\d+(\.\d+)?$/.test(val)) {
      valClass = 'text-[var(--warning)]';
    }

    return (
      <div key={idx} className="leading-[1.55] whitespace-pre">
        <span>{indent}</span>
        <span className="text-[var(--text-secondary)]">"{key}"</span>
        <span className="text-[var(--text-faint)]">: </span>
        <span className={valClass}>{val}</span>
        {hasComma && <span className="text-[var(--text-faint)]">,</span>}
      </div>
    );
  });
}

export const IpLookupView: React.FC<IpLookupViewProps> = ({ onBack }) => {
  const [queryInput, setQueryInput] = useState('');
  const [activeQuery, setActiveQuery] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [payload, setPayload] = useState<IpApiLookupPayload | null>(null);
  const [copiedTarget, setCopiedTarget] = useState<string | null>(null);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  const runLookup = useCallback(async (q: string) => {
    setLoading(true);
    setError(null);
    const trimmed = q.trim();
    setActiveQuery(trimmed);

    try {
      const res = await invoke<IpApiLookupPayload>('fetch_ip_api_info', {
        query: trimmed || null,
      });
      setPayload(res);
      if (res.ip_info?.status === 'fail') {
        setError(res.ip_info.message || 'Lookup failed');
      }
    } catch (err: any) {
      setError(String(err?.message || err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    runLookup('');
  }, [runLookup]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        onBack();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onBack]);

  const handleCopy = (label: string, text: string) => {
    navigator.clipboard.writeText(text);
    setCopiedTarget(label);
    if (copyTimerRef.current) window.clearTimeout(copyTimerRef.current);
    copyTimerRef.current = window.setTimeout(() => setCopiedTarget(null), 1500);
  };

  const ip = payload?.ip_info;
  const dns = payload?.dns_info?.dns;
  const orderedIpObj = ip ? orderIpApiFields(ip) : null;

  const formatOffset = (sec?: number) => {
    if (typeof sec !== 'number') return '';
    const sign = sec >= 0 ? '+' : '-';
    const abs = Math.abs(sec);
    const hrs = Math.floor(abs / 3600);
    const mins = Math.floor((abs % 3600) / 60);
    return `UTC${sign}${hrs}${mins ? `:${String(mins).padStart(2, '0')}` : ''}`;
  };

  return (
    <div className="flex-1 flex flex-col min-h-0 bg-[var(--bg-base)] animate-fadeIn">
      {/* Sub-header */}
      <div className="mx-3.5 mt-3 flex items-center justify-between gap-2">
        <button
          type="button"
          onClick={onBack}
          className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg bg-[var(--bg-surface)] hover:bg-[var(--bg-hover)] border border-[var(--border-default)] text-xs font-medium text-[var(--text-primary)] transition-colors active:scale-95"
        >
          <ArrowLeft className="w-3.5 h-3.5 text-[var(--accent)]" />
          <span>Monitor</span>
        </button>

        <div className="flex items-center gap-1.5">
          <Globe className="w-3.5 h-3.5 text-[var(--accent)]" />
          <span className="text-xs font-semibold text-[var(--text-primary)]">IP & DNS</span>
          <span className="text-[0.625rem] font-mono px-1.5 py-0.5 rounded bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-border)]">
            ip-api.com
          </span>
        </div>

        <button
          type="button"
          onClick={() => runLookup(activeQuery)}
          disabled={loading}
          className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-[var(--bg-surface)] hover:bg-[var(--bg-hover)] border border-[var(--border-default)] text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors active:scale-95"
          title="Refresh IP & DNS info"
        >
          <RefreshCw className={`w-3.5 h-3.5 text-[var(--accent)] ${loading ? 'animate-spin' : ''}`} />
          <span>Refresh</span>
        </button>
      </div>

      {/* Query Form */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          runLookup(queryInput);
        }}
        className="mx-3.5 mt-2.5 flex items-center gap-2"
      >
        <div className="relative flex-1">
          <Search className="absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-[var(--text-muted)] pointer-events-none" />
          <input
            type="text"
            value={queryInput}
            onChange={(e) => setQueryInput(e.target.value)}
            placeholder="Query IP or domain (blank = my IP)..."
            className="w-full bg-[var(--bg-surface)] border border-[var(--border-default)] rounded-lg pl-8 pr-7 py-1.5 text-xs text-[var(--text-primary)] placeholder-[var(--text-muted)] font-mono focus:outline-none focus:border-[var(--accent)] transition-colors"
          />
          {queryInput && (
            <button
              type="button"
              onClick={() => {
                setQueryInput('');
                if (activeQuery) runLookup('');
              }}
              className="absolute right-2 top-1/2 -translate-y-1/2 text-[0.6875rem] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
              title="Reset to my IP"
            >
              ✕
            </button>
          )}
        </div>

        <button
          type="submit"
          disabled={loading}
          className="px-3 py-1.5 bg-[var(--accent)] hover:opacity-90 text-[var(--on-accent)] font-semibold text-xs rounded-lg transition-opacity active:scale-95"
        >
          Lookup
        </button>
      </form>

      {/* Scrollable Results */}
      <div className="flex-1 overflow-y-auto min-h-0 px-3.5 py-3 space-y-3">
        {loading && !payload && (
          <div className="p-8 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-default)] flex flex-col items-center justify-center gap-2.5 text-xs text-[var(--text-muted)]">
            <RefreshCw className="w-5 h-5 text-[var(--accent)] animate-spin" />
            <span>Querying ip-api.com...</span>
          </div>
        )}

        {error && (
          <div className="p-3 rounded-xl bg-[var(--danger-tint)] border border-[var(--danger-border)] text-[var(--danger)] text-xs font-mono flex items-center gap-2">
            <AlertCircle className="w-4 h-4 flex-shrink-0" />
            <span className="break-words">{error}</span>
          </div>
        )}

        {ip && ip.status !== 'fail' && (
          <>
            {/* Summary IP Card */}
            <div className="p-3.5 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-default)] shadow-[var(--card-shadow)] space-y-3">
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <span className="text-[0.65625rem] font-sans uppercase tracking-wider text-[var(--text-muted)] font-semibold">
                    {activeQuery ? 'Target IP' : 'Public Exit IP'}
                  </span>
                  <div className="flex items-center gap-2 mt-0.5">
                    <span className="text-base font-mono font-bold text-[var(--accent)] tracking-tight select-text">
                      {ip.query || '—'}
                    </span>
                    {ip.query && (
                      <button
                        type="button"
                        onClick={() => handleCopy('ip', ip.query!)}
                        className="p-1 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--accent)] transition-colors"
                        title="Copy IP"
                      >
                        {copiedTarget === 'ip' ? (
                          <Check className="w-3.5 h-3.5 text-[var(--success)]" />
                        ) : (
                          <Copy className="w-3.5 h-3.5" />
                        )}
                      </button>
                    )}
                  </div>
                </div>

                {/* Network Type Flags */}
                <div className="flex flex-wrap items-center justify-end gap-1">
                  {ip.countryCode && (
                    <span className="px-2 py-0.5 rounded-md text-[0.65625rem] font-mono font-semibold bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-border)]">
                      {ip.countryCode}
                    </span>
                  )}
                  {ip.hosting && (
                    <span className="px-2 py-0.5 rounded-md text-[0.65625rem] font-mono font-medium bg-[var(--warning-tint)] text-[var(--warning)] border border-[var(--warning-border)]">
                      Hosting
                    </span>
                  )}
                  {ip.proxy && (
                    <span className="px-2 py-0.5 rounded-md text-[0.65625rem] font-mono font-medium bg-[var(--danger-tint)] text-[var(--danger)] border border-[var(--danger-border)]">
                      Proxy
                    </span>
                  )}
                  {ip.mobile && (
                    <span className="px-2 py-0.5 rounded-md text-[0.65625rem] font-mono font-medium bg-[var(--hybrid-tint)] text-[var(--hybrid)] border border-[var(--hybrid-border)]">
                      Mobile
                    </span>
                  )}
                </div>
              </div>

              {/* Location & ISP Grid */}
              <div className="grid grid-cols-2 gap-2.5 pt-2.5 border-t border-[var(--border-subtle)] text-[0.71875rem]">
                <div className="space-y-0.5 min-w-0">
                  <div className="flex items-center gap-1 text-[0.65625rem] text-[var(--text-muted)]">
                    <MapPin className="w-3 h-3 text-[var(--accent)]" />
                    <span>Location</span>
                  </div>
                  <div className="text-[var(--text-primary)] font-medium truncate">
                    {[ip.city, ip.regionName, ip.country].filter(Boolean).join(', ') || '—'}
                  </div>
                  <div className="text-[0.65625rem] font-mono text-[var(--text-muted)]">
                    {ip.lat !== undefined && ip.lon !== undefined
                      ? `${ip.lat}, ${ip.lon}`
                      : '—'}
                    {ip.zip ? ` · ${ip.zip}` : ''}
                  </div>
                </div>

                <div className="space-y-0.5 min-w-0">
                  <div className="flex items-center gap-1 text-[0.65625rem] text-[var(--text-muted)]">
                    <Server className="w-3 h-3 text-[var(--accent)]" />
                    <span>ISP / Org</span>
                  </div>
                  <div
                    className="text-[var(--text-primary)] font-medium truncate"
                    title={ip.isp || ip.org || ''}
                  >
                    {ip.isp || ip.org || '—'}
                  </div>
                  <div
                    className="text-[0.65625rem] font-mono text-[var(--text-muted)] truncate"
                    title={ip.as || ''}
                  >
                    {ip.as || ip.asname || '—'}
                  </div>
                </div>

                <div className="space-y-0.5 min-w-0">
                  <div className="text-[0.65625rem] text-[var(--text-muted)]">Timezone</div>
                  <div className="text-[var(--text-secondary)] font-mono text-[0.6875rem] truncate">
                    {ip.timezone || '—'}{' '}
                    {ip.offset !== undefined && (
                      <span className="text-[var(--text-muted)]">({formatOffset(ip.offset)})</span>
                    )}
                  </div>
                </div>

                <div className="space-y-0.5 min-w-0">
                  <div className="text-[0.65625rem] text-[var(--text-muted)]">Region / Currency</div>
                  <div className="text-[var(--text-secondary)] font-mono text-[0.6875rem] truncate">
                    {[ip.continent, ip.currency].filter(Boolean).join(' · ') || '—'}
                  </div>
                </div>
              </div>
            </div>

            {/* EDNS DNS Resolver Card */}
            {!activeQuery && (
              <div className="p-3.5 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-default)] shadow-[var(--card-shadow)] space-y-1.5">
                <div className="flex items-center justify-between">
                  <div className="flex items-center gap-1.5 text-[0.6875rem] font-semibold text-[var(--text-primary)]">
                    <Shield className="w-3.5 h-3.5 text-[var(--upload-color)]" />
                    <span>DNS Resolver (EDNS)</span>
                  </div>
                  {dns?.ip && (
                    <button
                      type="button"
                      onClick={() => handleCopy('dns', dns.ip!)}
                      className="flex items-center gap-1 text-[0.65625rem] font-mono text-[var(--text-muted)] hover:text-[var(--accent)] transition-colors"
                    >
                      {copiedTarget === 'dns' ? (
                        <>
                          <Check className="w-3 h-3 text-[var(--success)]" />
                          <span className="text-[var(--success)]">Copied</span>
                        </>
                      ) : (
                        <>
                          <Copy className="w-3 h-3" />
                          <span>Copy DNS</span>
                        </>
                      )}
                    </button>
                  )}
                </div>

                {dns ? (
                  <div className="flex items-center justify-between gap-2 pt-1 text-xs font-mono">
                    <span className="text-[var(--upload-color)] font-semibold select-text">
                      {dns.ip || '—'}
                    </span>
                    <span className="text-[var(--text-secondary)] font-sans text-[0.71875rem] truncate">
                      {dns.geo || '—'}
                    </span>
                  </div>
                ) : (
                  <div className="text-[0.6875rem] text-[var(--text-muted)] font-mono">
                    {payload?.dns_error || 'DNS check unavailable'}
                  </div>
                )}
              </div>
            )}

            {/* Raw Formatted JSON Cards (ip-api.com format) */}
            {orderedIpObj && (
              <div className="rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-default)] overflow-hidden">
                <div className="px-3 py-2 bg-[var(--bg-surface)] border-b border-[var(--border-subtle)] flex items-center justify-between">
                  <div className="flex items-center gap-1.5 text-[0.6875rem] font-mono text-[var(--text-secondary)]">
                    <Wifi className="w-3 h-3 text-[var(--accent)]" />
                    <span>ip-api.com/json</span>
                  </div>
                  <button
                    type="button"
                    onClick={() =>
                      handleCopy('json-ip', JSON.stringify(orderedIpObj, null, 2))
                    }
                    className="flex items-center gap-1 text-[0.65625rem] font-sans text-[var(--text-muted)] hover:text-[var(--accent)] transition-colors"
                  >
                    {copiedTarget === 'json-ip' ? (
                      <>
                        <Check className="w-3 h-3 text-[var(--success)]" />
                        <span className="text-[var(--success)]">Copied</span>
                      </>
                    ) : (
                      <>
                        <Copy className="w-3 h-3" />
                        <span>Copy JSON</span>
                      </>
                    )}
                  </button>
                </div>
                <pre className="p-3 text-[0.6875rem] font-mono overflow-x-auto select-text">
                  {renderJsonLines(orderedIpObj)}
                </pre>
              </div>
            )}

            {payload?.dns_info && (
              <div className="rounded-xl bg-[var(--bg-canvas)] border border-[var(--border-default)] overflow-hidden">
                <div className="px-3 py-2 bg-[var(--bg-surface)] border-b border-[var(--border-subtle)] flex items-center justify-between">
                  <span className="text-[0.6875rem] font-mono text-[var(--text-secondary)]">
                    edns.ip-api.com/json
                  </span>
                  <button
                    type="button"
                    onClick={() =>
                      handleCopy('json-dns', JSON.stringify(payload.dns_info, null, 2))
                    }
                    className="flex items-center gap-1 text-[0.65625rem] font-sans text-[var(--text-muted)] hover:text-[var(--accent)] transition-colors"
                  >
                    {copiedTarget === 'json-dns' ? (
                      <>
                        <Check className="w-3 h-3 text-[var(--success)]" />
                        <span className="text-[var(--success)]">Copied</span>
                      </>
                    ) : (
                      <>
                        <Copy className="w-3 h-3" />
                        <span>Copy JSON</span>
                      </>
                    )}
                  </button>
                </div>
                <pre className="p-3 text-[0.6875rem] font-mono overflow-x-auto select-text">
                  {renderJsonLines(payload.dns_info)}
                </pre>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
};
