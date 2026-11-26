import React, { memo } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke } from '@tauri-apps/api/core';
import { Radio, Minus, X, RotateCcw, ArrowDownCircle, Router } from 'lucide-react';

interface TitleBarProps {
  onReset: () => void;
  resetting: boolean;
  updateAvailable?: boolean;
  latestVersion?: string;
  onOpenUpdate?: () => void;
  onOpenMikroTik?: () => void;
  mikrotikStatus?: 'connected' | 'degraded' | 'disabled';
}

const appWindow = getCurrentWindow();

export const TitleBar: React.FC<TitleBarProps> = memo(({
  onReset,
  resetting,
  updateAvailable,
  latestVersion,
  onOpenUpdate,
  onOpenMikroTik,
  mikrotikStatus = 'disabled',
}) => {
  const handleMinimize = (e: React.MouseEvent) => {
    e.stopPropagation();
    invoke('minimize_window');
  };

  const handleClose = (e: React.MouseEvent) => {
    e.stopPropagation();
    invoke('close_window');
  };

  const handleReset = (e: React.MouseEvent) => {
    e.stopPropagation();
    onReset();
  };

  const handleOpenUpdate = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (onOpenUpdate) onOpenUpdate();
  };

  const handleOpenMikroTik = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (onOpenMikroTik) onOpenMikroTik();
  };

  const handleMouseDown = (e: React.MouseEvent) => {
    if (e.button === 0 && !(e.target as HTMLElement).closest('.no-drag')) {
      appWindow.startDragging();
    }
  };

  return (
    <div
      data-tauri-drag-region
      onMouseDown={handleMouseDown}
      className="h-9 w-full bg-obsidian-900 border-b border-white/[0.05] flex items-center justify-between px-3 select-none flex-shrink-0 z-50 titlebar-drag-region cursor-default"
    >
      {/* Left: Brand with tiny radar icon */}
      <div data-tauri-drag-region className="flex items-center gap-1.5 pointer-events-none">
        <div className="relative flex items-center justify-center w-3.5 h-3.5">
          <span className="absolute w-2.5 h-2.5 rounded-full bg-cyan-glow/25 animate-ping" />
          <Radio className="w-3.5 h-3.5 text-cyan-neon relative z-10" />
        </div>
        <span className="font-bold text-[13px] tracking-tight text-slate-100 font-sans">
          KojaRaft<span className="text-cyan-neon">?!</span>
        </span>
      </div>

      {/* Right: Sleek minimal window controls */}
      <div className="flex items-center gap-0.5 no-drag pointer-events-auto">
        {updateAvailable && (
          <button
            onClick={handleOpenUpdate}
            title={`Update v${latestVersion} available! Click to download`}
            className="flex items-center gap-1 px-1.5 py-0.5 mr-1 bg-cyan-neon/15 hover:bg-cyan-neon/25 border border-cyan-neon/40 text-cyan-neon rounded text-[10px] font-mono transition-all no-drag animate-pulse"
          >
            <ArrowDownCircle className="w-2.5 h-2.5" />
            <span>v{latestVersion}</span>
          </button>
        )}

        {/* MikroTik RouterOS Gateway Button with Status Beacon */}
        <button
          onClick={handleOpenMikroTik}
          title={
            mikrotikStatus === 'connected'
              ? 'MikroTik Gateway Connected - Click to configure'
              : mikrotikStatus === 'degraded'
              ? 'MikroTik Gateway Offline/Unreachable - Click to configure'
              : 'MikroTik RouterOS Integration - Click to configure'
          }
          className="relative w-6 h-6 flex items-center justify-center text-slate-400 hover:text-cyan-neon hover:bg-white/[0.05] rounded transition-colors no-drag"
        >
          <Router className="w-3.5 h-3.5" />
          <span
            className={`absolute top-1 right-1 w-1.5 h-1.5 rounded-full ${
              mikrotikStatus === 'connected'
                ? 'bg-cyan-neon shadow-[0_0_6px_rgba(56,189,248,0.9)] animate-pulse'
                : mikrotikStatus === 'degraded'
                ? 'bg-amber-400 shadow-[0_0_6px_rgba(251,191,36,0.8)]'
                : 'bg-slate-600'
            }`}
          />
        </button>

        <button
          onClick={handleReset}
          disabled={resetting}
          title="Reset session counters"
          className="w-6 h-6 flex items-center justify-center text-slate-400 hover:text-slate-200 hover:bg-white/[0.05] rounded transition-colors no-drag"
        >
          <RotateCcw className={`w-3 h-3 ${resetting ? 'animate-spin text-cyan-neon' : ''}`} />
        </button>

        <button
          onClick={handleMinimize}
          className="w-6 h-6 flex items-center justify-center text-slate-400 hover:text-slate-100 hover:bg-white/[0.05] rounded transition-colors no-drag"
          title="Minimize"
        >
          <Minus className="w-3 h-3" />
        </button>

        <button
          onClick={handleClose}
          className="w-6 h-6 flex items-center justify-center text-slate-400 hover:text-white hover:bg-rose-600/80 rounded transition-colors no-drag"
          title="Close"
        >
          <X className="w-3 h-3" />
        </button>
      </div>
    </div>
  );
});
