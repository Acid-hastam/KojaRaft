import React from 'react';
import { ArrowDown, ArrowUp } from 'lucide-react';
import { formatSpeed, formatBytes } from '../utils/format';
import { RouterStats } from '../types';

interface SpeedTickerProps {
  downloadSpeed: number;
  uploadSpeed: number;
  sessionTotal: number;
  activeCount: number;
  routerStats?: RouterStats;
}

export const SpeedTicker: React.FC<SpeedTickerProps> = ({
  downloadSpeed,
  uploadSpeed,
  sessionTotal,
  activeCount,
  routerStats,
}) => {
  const isRouterEnabled = Boolean(routerStats);
  const isRouterConnected = Boolean(routerStats && routerStats.connected);

  if (isRouterEnabled && routerStats) {
    return (
      <div className="mx-3 mt-2.5 px-3.5 py-2 rounded-lg bg-obsidian-800 border border-white/[0.05] flex flex-col gap-1.5 shadow-sm select-none transition-all duration-150">
        {/* Dual Telemetry: Host vs Router */}
        <div className="flex items-center justify-between font-mono text-[11px] gap-2">
          {/* Left: Host */}
          <div className="flex items-center gap-2 min-w-0">
            <span className="text-[9px] text-slate-400 font-sans uppercase font-bold tracking-wider flex-shrink-0">
              Host
            </span>
            <div className="flex items-center gap-1.5 text-slate-100">
              <span className="flex items-center gap-0.5">
                <ArrowDown className={`w-3 h-3 ${downloadSpeed > 1024 ? 'text-cyan-neon animate-pulse' : 'text-slate-500'}`} />
                <span className={`tabular-nums font-semibold ${downloadSpeed > 1024 ? 'text-cyan-neon' : 'text-slate-300'}`}>
                  {formatSpeed(downloadSpeed)}
                </span>
              </span>
              <span className="flex items-center gap-0.5">
                <ArrowUp className={`w-3 h-3 ${uploadSpeed > 1024 ? 'text-indigo-400 animate-pulse' : 'text-slate-500'}`} />
                <span className={`tabular-nums font-semibold ${uploadSpeed > 1024 ? 'text-indigo-300' : 'text-slate-300'}`}>
                  {formatSpeed(uploadSpeed)}
                </span>
              </span>
            </div>
          </div>

          {/* Center Divider */}
          <div className="w-[1px] h-3.5 bg-white/[0.08] flex-shrink-0" />

          {/* Right: Router */}
          <div className="flex items-center gap-2 min-w-0">
            <div
              className="flex items-center gap-1.5 flex-shrink-0"
              title={
                isRouterConnected
                  ? `${routerStats.identity || 'MikroTik Gateway'} (${routerStats.wan_interface})`
                  : routerStats.last_error || 'Router unreachable'
              }
            >
              <span
                className={`w-1.5 h-1.5 rounded-full ${
                  isRouterConnected
                    ? 'bg-cyan-neon shadow-[0_0_6px_rgba(56,189,248,0.8)] animate-pulse'
                    : 'bg-amber-400 shadow-[0_0_5px_rgba(251,191,36,0.7)]'
                }`}
              />
              <span
                className={`text-[9px] font-sans uppercase font-bold tracking-wider ${
                  isRouterConnected ? 'text-cyan-neon/90' : 'text-amber-300/90'
                }`}
              >
                Router
              </span>
            </div>

            {isRouterConnected ? (
              <div className="flex items-center gap-1.5 text-slate-100">
                <span className="flex items-center gap-0.5">
                  <ArrowDown className={`w-3 h-3 ${routerStats.download_speed > 1024 ? 'text-cyan-neon animate-pulse' : 'text-slate-500'}`} />
                  <span className={`tabular-nums font-semibold ${routerStats.download_speed > 1024 ? 'text-cyan-neon' : 'text-slate-300'}`}>
                    {formatSpeed(routerStats.download_speed)}
                  </span>
                </span>
                <span className="flex items-center gap-0.5">
                  <ArrowUp className={`w-3 h-3 ${routerStats.upload_speed > 1024 ? 'text-indigo-400 animate-pulse' : 'text-slate-500'}`} />
                  <span className={`tabular-nums font-semibold ${routerStats.upload_speed > 1024 ? 'text-indigo-300' : 'text-slate-300'}`}>
                    {formatSpeed(routerStats.upload_speed)}
                  </span>
                </span>
              </div>
            ) : (
              <span
                className="text-[10px] font-mono text-amber-300/80 truncate"
                title={routerStats.last_error || 'Connecting to RouterOS...'}
              >
                Offline
              </span>
            )}
          </div>
        </div>

        {/* Sub-bar: Session Total, WAN Interface, Active Count */}
        <div className="flex items-center justify-between text-[10px] font-mono text-slate-400 border-t border-white/[0.04] pt-1">
          <div className="flex items-center gap-1.5">
            <span className="text-slate-500">Session:</span>
            <span className="text-slate-200 font-medium tabular-nums">{formatBytes(sessionTotal)}</span>
          </div>
          <div className="flex items-center gap-2">
            <span className="text-slate-400 text-[9px] font-mono" title="MikroTik WAN Interface">
              WAN: {routerStats.wan_interface || 'ether1'}
            </span>
            <span className="text-white/20">•</span>
            <span className="text-[9px] text-cyan-neon/90 bg-cyan-electric/15 border border-cyan-electric/20 px-1.5 py-[0.5px] rounded">
              {activeCount} active
            </span>
          </div>
        </div>
      </div>
    );
  }

  // Standard Single-Host Ticker
  return (
    <div className="mx-3 mt-2.5 px-3.5 py-2.5 rounded-lg bg-obsidian-800 border border-white/[0.05] flex items-center justify-between shadow-sm select-none">
      {/* Left: Combined network rate pill */}
      <div className="flex items-center gap-3.5 font-mono text-xs">
        {/* Download */}
        <div className="flex items-center gap-1.5 text-slate-100">
          <ArrowDown className={`w-3.5 h-3.5 ${downloadSpeed > 1024 ? 'text-cyan-neon animate-pulse' : 'text-slate-500'}`} />
          <span className={`tabular-nums font-semibold ${downloadSpeed > 1024 ? 'text-cyan-neon' : 'text-slate-300'}`}>
            {formatSpeed(downloadSpeed)}
          </span>
        </div>

        <div className="w-[1px] h-3.5 bg-white/[0.08]" />

        {/* Upload */}
        <div className="flex items-center gap-1.5 text-slate-100">
          <ArrowUp className={`w-3.5 h-3.5 ${uploadSpeed > 1024 ? 'text-indigo-400 animate-pulse' : 'text-slate-500'}`} />
          <span className={`tabular-nums font-semibold ${uploadSpeed > 1024 ? 'text-indigo-300' : 'text-slate-300'}`}>
            {formatSpeed(uploadSpeed)}
          </span>
        </div>
      </div>

      {/* Right: Session total & active apps count */}
      <div className="flex items-center gap-2 font-mono text-[11px] text-slate-400">
        <span className="text-slate-300 font-medium tabular-nums">{formatBytes(sessionTotal)}</span>
        <span className="text-white/20">•</span>
        <span className="text-[10px] text-cyan-neon/90 bg-cyan-electric/15 border border-cyan-electric/20 px-1.5 py-[0.5px] rounded">
          {activeCount} active
        </span>
      </div>
    </div>
  );
};
