import React, { memo } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Radio, Minus, X, RotateCcw, ArrowDownCircle, Router, Globe } from 'lucide-react';
import { ThemeSwitcher } from './ThemeSwitcher';
import { ThemeMode } from '../utils/theme';

interface TitleBarProps {
  onReset: () => void;
  resetting: boolean;
  updateAvailable?: boolean;
  latestVersion?: string;
  onOpenUpdate?: () => void;
  onOpenMikroTik?: () => void;
  mikrotikStatus?: 'connected' | 'degraded' | 'disabled';
  onToggleIpLookup?: () => void;
  ipLookupActive?: boolean;
  themeMode: ThemeMode;
  onChangeTheme: (mode: ThemeMode) => void;
}

export const TitleBar: React.FC<TitleBarProps> = memo(({
  onReset,
  resetting,
  updateAvailable,
  latestVersion,
  onOpenUpdate,
  onOpenMikroTik,
  mikrotikStatus = 'disabled',
  onToggleIpLookup,
  ipLookupActive = false,
  themeMode,
  onChangeTheme,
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
    onOpenUpdate?.();
  };

  const handleOpenMikroTik = (e: React.MouseEvent) => {
    e.stopPropagation();
    onOpenMikroTik?.();
  };

  const handleDoubleClick = (e: React.MouseEvent) => {
    if (!(e.target as HTMLElement).closest('.no-drag')) {
      invoke('toggle_maximize_window');
    }
  };

  return (
    <div
      data-tauri-drag-region
      onDoubleClick={handleDoubleClick}
      className="h-[40px] w-full bg-[var(--bg-canvas)] border-b border-[var(--border-default)] flex items-center justify-between px-[14px] select-none flex-shrink-0 z-40 titlebar-drag-region cursor-default"
    >
      {/* Left: Brand */}
      <div data-tauri-drag-region className="flex items-center gap-[8px] pointer-events-none min-w-0">
        <div className="relative flex items-center justify-center w-[16px] h-[16px] flex-shrink-0">
          <span className="absolute w-[14px] h-[14px] rounded-full bg-[var(--accent-tint-strong)] animate-breathe" />
          <Radio className="w-[14px] h-[14px] text-[var(--accent)] relative z-10" />
        </div>
        <span className="font-semibold text-[13.5px] tracking-tight text-[var(--text-primary)] font-sans truncate">
          KojaRaft<span className="text-[var(--accent)]">?!</span>
        </span>
      </div>

      {/* Right: Theme Switcher + Utility Actions + Window Controls */}
      <div className="flex items-center gap-[4px] no-drag pointer-events-auto flex-shrink-0">
        {updateAvailable && (
          <button
            type="button"
            onClick={handleOpenUpdate}
            title={`Update v${latestVersion} available`}
            className="flex items-center gap-[4px] px-[8px] py-[2px] mr-[4px] bg-[var(--accent-tint)] hover:bg-[var(--accent-tint-strong)] border border-[var(--accent-border)] text-[var(--accent)] rounded-md text-[10.5px] font-mono font-medium transition-all duration-150 active:scale-95 no-drag"
          >
            <ArrowDownCircle className="w-[12px] h-[12px]" />
            <span>v{latestVersion}</span>
          </button>
        )}

        <ThemeSwitcher mode={themeMode} onChange={onChangeTheme} />

        <div className="w-px h-[14px] bg-[var(--border-default)] mx-[4px]" />

        {/* IP & DNS Inspector Toggle */}
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onToggleIpLookup?.();
          }}
          title="IP & DNS Lookup (ip-api.com)"
          className={`w-[28px] h-[28px] flex items-center justify-center rounded-md transition-colors duration-150 active:scale-95 no-drag ${
            ipLookupActive
              ? 'bg-[var(--accent-tint)] text-[var(--accent)] border border-[var(--accent-border)]'
              : 'text-[var(--text-muted)] hover:text-[var(--accent)] hover:bg-[var(--bg-hover)]'
          }`}
        >
          <Globe className="w-[14px] h-[14px]" />
        </button>

        {/* MikroTik Gateway Button with Status Beacon */}
        <button
          type="button"
          onClick={handleOpenMikroTik}
          title={
            mikrotikStatus === 'connected'
              ? 'MikroTik connected'
              : mikrotikStatus === 'degraded'
              ? 'MikroTik offline'
              : 'Configure MikroTik RouterOS'
          }
          className="relative w-[28px] h-[28px] flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--accent)] hover:bg-[var(--bg-hover)] rounded-md transition-colors duration-150 active:scale-95 no-drag"
        >
          <Router className="w-[14px] h-[14px]" />
          <span
            className={`absolute top-[6px] right-[6px] w-[6px] h-[6px] rounded-full ${
              mikrotikStatus === 'connected'
                ? 'bg-[var(--accent)] shadow-[var(--accent-glow)] animate-breathe'
                : mikrotikStatus === 'degraded'
                ? 'bg-[var(--warning)]'
                : 'bg-[var(--text-faint)]'
            }`}
          />
        </button>

        <button
          type="button"
          onClick={handleReset}
          disabled={resetting}
          title="Reset session counters"
          className="w-[28px] h-[28px] flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] rounded-md transition-colors duration-150 active:scale-95 no-drag"
        >
          <RotateCcw
            className={`w-[14px] h-[14px] transition-transform duration-300 ${
              resetting ? 'animate-spin text-[var(--accent)]' : ''
            }`}
          />
        </button>

        <button
          type="button"
          onClick={handleMinimize}
          className="w-[28px] h-[28px] flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] rounded-md transition-colors duration-150 active:scale-95 no-drag"
          title="Minimize"
        >
          <Minus className="w-[14px] h-[14px]" />
        </button>

        <button
          type="button"
          onClick={handleClose}
          className="w-[28px] h-[28px] flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--danger)] hover:bg-[var(--danger-tint)] rounded-md transition-colors duration-150 active:scale-95 no-drag"
          title="Close"
        >
          <X className="w-[14px] h-[14px]" />
        </button>
      </div>
    </div>
  );
});
