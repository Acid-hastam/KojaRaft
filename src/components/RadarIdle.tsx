import React from 'react';
import { Radio } from 'lucide-react';

interface RadarIdleProps {
  message?: string;
  subMessage?: string;
}

export const RadarIdle: React.FC<RadarIdleProps> = ({
  message = "Network Quiet",
  subMessage = "No active network consumption detected",
}) => {
  return (
    <div className="flex-1 flex flex-col items-center justify-center p-6 select-none">
      {/* Compact Concentric Radar Rings */}
      <div className="relative flex items-center justify-center w-28 h-28">
        {/* Ring 3 */}
        <div className="absolute inset-0 rounded-full border border-cyan-neon/[0.08] radar-wave-3" />
        {/* Ring 2 */}
        <div className="absolute inset-3 rounded-full border border-cyan-neon/[0.12] radar-wave-2" />
        {/* Ring 1 */}
        <div className="absolute inset-6 rounded-full border border-cyan-neon/[0.18] radar-wave-1" />

        {/* Center Radar Anvil / Pulse Orb */}
        <div className="relative z-10 w-10 h-10 rounded-full bg-obsidian-800 border border-cyan-neon/30 flex items-center justify-center shadow-md shadow-cyan-electric/15">
          <Radio className="w-4 h-4 text-cyan-neon" />
        </div>
      </div>

      <div className="mt-3 text-center">
        <h4 className="text-xs font-semibold text-slate-200 tracking-wide font-sans">
          {message}
        </h4>
        <p className="mt-0.5 text-[10px] text-slate-400 font-sans max-w-[200px]">
          {subMessage}
        </p>
      </div>
    </div>
  );
};
