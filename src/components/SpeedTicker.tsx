import React from 'react';
import { ArrowDown, ArrowUp } from 'lucide-react';
import { formatSpeed, formatBytes } from '../utils/format';

interface SpeedTickerProps {
  downloadSpeed: number;
  uploadSpeed: number;
  sessionTotal: number;
  activeCount: number;
}

export const SpeedTicker: React.FC<SpeedTickerProps> = ({
  downloadSpeed,
  uploadSpeed,
  sessionTotal,
  activeCount,
}) => {
  return (
    <div className="mx-2.5 mt-2 px-3 py-2 rounded-lg bg-obsidian-800 border border-white/[0.05] flex items-center justify-between shadow-sm select-none">
      {/* Left: Combined network rate pill */}
      <div className="flex items-center gap-3 font-mono text-xs">
        {/* Download */}
        <div className="flex items-center gap-1 text-slate-100">
          <ArrowDown className={`w-3 h-3 ${downloadSpeed > 1024 ? 'text-cyan-neon animate-pulse' : 'text-slate-400'}`} />
          <span className={`tabular-nums font-semibold ${downloadSpeed > 1024 ? 'text-cyan-neon' : 'text-slate-300'}`}>
            {formatSpeed(downloadSpeed)}
          </span>
        </div>

        <div className="w-[1px] h-3 bg-white/[0.08]" />

        {/* Upload */}
        <div className="flex items-center gap-1 text-slate-100">
          <ArrowUp className={`w-3 h-3 ${uploadSpeed > 1024 ? 'text-indigo-400 animate-pulse' : 'text-slate-400'}`} />
          <span className={`tabular-nums font-semibold ${uploadSpeed > 1024 ? 'text-indigo-300' : 'text-slate-300'}`}>
            {formatSpeed(uploadSpeed)}
          </span>
        </div>
      </div>

      {/* Right: Session total & active apps count */}
      <div className="flex items-center gap-1.5 font-mono text-[11px] text-slate-400">
        <span className="text-slate-300 font-medium tabular-nums">{formatBytes(sessionTotal)}</span>
        <span className="text-white/20">•</span>
        <span className="text-[10px] text-cyan-neon/80 bg-cyan-electric/10 px-1 rounded">
          {activeCount} act
        </span>
      </div>
    </div>
  );
};
