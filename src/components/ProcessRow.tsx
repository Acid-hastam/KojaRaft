import React, { useState } from 'react';
import { Server, ChevronDown, Check, Copy } from 'lucide-react';
import { ProcessNetworkStats } from '../types';
import { formatSpeed, formatBytes } from '../utils/format';

interface ProcessRowProps {
  process: ProcessNetworkStats;
  isExpanded: boolean;
  onToggleExpand: () => void;
}

export const ProcessRow: React.FC<ProcessRowProps> = ({
  process,
  isExpanded,
  onToggleExpand,
}) => {
  const [copiedIp, setCopiedIp] = useState<string | null>(null);

  const currentSpeed = process.download_speed + process.upload_speed;
  const totalSession = process.session_download + process.session_upload;
  const isTrafficActive = currentSpeed > 100;

  const handleCopyIp = (text: string, e: React.MouseEvent) => {
    e.stopPropagation();
    navigator.clipboard.writeText(text);
    setCopiedIp(text);
    setTimeout(() => {
      setCopiedIp(null);
    }, 1500);
  };

  return (
    <div className="border-b border-white/[0.03] last:border-b-0 hover:bg-white/[0.02] transition-colors">
      <div
        onClick={onToggleExpand}
        className="px-2.5 py-1.5 flex items-center justify-between gap-2 cursor-pointer select-none"
      >
        {/* Left: Icon (18x18px) + Truncated Name */}
        <div className="flex items-center gap-2 min-w-0 flex-1">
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

          <div className="flex items-center gap-1.5 min-w-0">
            <span
              className={`text-xs font-medium truncate font-sans tracking-tight ${
                isTrafficActive ? 'text-slate-100 font-semibold' : 'text-slate-300'
              }`}
              title={`${process.name} (PID: ${process.pid})`}
            >
              {process.name}
            </span>

            {/* Middle: Route Indicator Badge */}
            {process.route_type === 'VPN' && (
              <span className="px-1 py-[1px] text-[8px] font-mono font-bold uppercase rounded bg-cyan-electric/15 text-cyan-neon border border-cyan-electric/30 flex-shrink-0">
                VPN
              </span>
            )}
            {process.route_type === 'DIRECT' && (
              <span className="px-1 py-[1px] text-[8px] font-mono font-medium uppercase rounded bg-white/[0.04] text-slate-400 border border-white/[0.05] flex-shrink-0">
                DIR
              </span>
            )}
            {process.route_type === 'HYBRID' && (
              <span className="px-1 py-[1px] text-[8px] font-mono font-medium uppercase rounded bg-teal-500/15 text-teal-300 border border-teal-500/30 flex-shrink-0">
                HYB
              </span>
            )}
          </div>
        </div>

        {/* Right: Live Download (cyan) & Upload (teal) + Total Session underneath + Aligned Chevron */}
        <div className="flex items-center gap-1.5 flex-shrink-0 text-right">
          <div className="flex flex-col items-end leading-tight font-mono tabular-nums">
            <div className="flex items-center gap-1.5 text-xs font-semibold">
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
            <span className="text-[10px] text-slate-400">
              {formatBytes(totalSession)}
            </span>
          </div>

          <div className="w-3.5 h-7 flex items-center justify-center text-slate-400 flex-shrink-0">
            <ChevronDown
              className={`w-3 h-3 transition-transform duration-200 ${
                isExpanded ? 'rotate-0 text-cyan-neon' : '-rotate-90 text-slate-400'
              }`}
            />
          </div>
        </div>
      </div>

      {/* Expanded Endpoint Drawer */}
      {isExpanded && (
        <div className="bg-obsidian-950/80 px-3 py-2 border-t border-white/[0.04] space-y-1.5">
          {/* Metadata Bar */}
          <div className="flex items-center justify-between text-[10px] font-mono">
            <span className="text-slate-400">
              PID <span className="text-slate-200 font-semibold">{process.pid}</span> •{' '}
              <span className="text-slate-200">{process.active_sockets}</span> socket
              {process.active_sockets !== 1 ? 's' : ''}
            </span>
            <span
              className={`px-1.5 py-0.5 rounded text-[8px] font-bold uppercase tracking-wider ${
                process.route_type === 'VPN'
                  ? 'bg-cyan-electric/20 text-cyan-neon border border-cyan-electric/30'
                  : process.route_type === 'HYBRID'
                  ? 'bg-teal-500/20 text-teal-300 border border-teal-500/30'
                  : 'bg-white/[0.05] text-slate-400 border border-white/[0.05]'
              }`}
            >
              {process.route_type === 'VPN'
                ? 'VPN Tunneled'
                : process.route_type === 'HYBRID'
                ? 'Hybrid Route'
                : 'Direct Route'}
            </span>
          </div>

          {/* Clean path display */}
          {process.exe_path && (
            <div
              className="text-[9px] font-mono text-slate-400 truncate bg-obsidian-900/60 px-1.5 py-0.5 rounded border border-white/[0.02]"
              title={process.exe_path}
            >
              {process.exe_path}
            </div>
          )}

          {/* Socket Endpoints with click-to-copy */}
          <div className="space-y-1 pt-0.5">
            {process.top_endpoints.length === 0 ? (
              <div className="text-[10px] text-slate-400 italic py-1">No active sockets.</div>
            ) : (
              process.top_endpoints.map((ep, idx) => {
                const isCopied = copiedIp === ep.remote;
                return (
                  <div
                    key={idx}
                    onClick={(e) => handleCopyIp(ep.remote, e)}
                    className="flex items-center justify-between text-[10px] font-mono py-1 px-2 rounded bg-obsidian-900/80 border border-white/[0.02] hover:border-cyan-neon/30 hover:bg-white/[0.04] transition-all cursor-pointer group"
                    title="Click to copy IP address"
                  >
                    <div className="flex items-center gap-1.5 min-w-0">
                      <span
                        className={`w-1.5 h-1.5 rounded-full flex-shrink-0 ${
                          ep.is_vpn
                            ? 'bg-cyan-neon shadow-[0_0_6px_rgba(56,189,248,0.6)]'
                            : 'bg-slate-400'
                        }`}
                      />
                      <span
                        className={`truncate ${
                          ep.is_vpn ? 'text-cyan-neon font-medium' : 'text-slate-300'
                        } group-hover:underline`}
                      >
                        {ep.remote}
                      </span>

                      {isCopied ? (
                        <span className="text-cyan-neon text-[9px] flex items-center gap-0.5 font-sans px-1 rounded bg-cyan-electric/15 border border-cyan-electric/30 ml-1">
                          <Check className="w-2.5 h-2.5" /> Copied!
                        </span>
                      ) : (
                        <Copy className="w-2.5 h-2.5 text-slate-500 opacity-0 group-hover:opacity-100 transition-opacity ml-1 flex-shrink-0" />
                      )}
                    </div>

                    <div className="flex items-center gap-1.5 flex-shrink-0 text-[9px]">
                      <span
                        className={`px-1 py-[1px] rounded font-bold uppercase tracking-wide ${
                          ep.is_vpn
                            ? 'bg-cyan-electric/20 text-cyan-neon border border-cyan-electric/30'
                            : 'bg-white/[0.04] text-slate-400 border border-white/[0.05]'
                        }`}
                      >
                        {ep.is_vpn ? 'VPN' : 'DIR'}
                      </span>
                      <span className="text-slate-400 font-mono">• {ep.state}</span>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}
    </div>
  );
};
