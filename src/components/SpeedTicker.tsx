import React, { memo } from 'react';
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

export const SpeedTicker: React.FC<SpeedTickerProps> = memo(({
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
      <div className="mx-3.5 mt-3 px-3.5 py-2.5 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-default)] shadow-[var(--card-shadow)] flex flex-col gap-2 select-none">
        {/* Dual Telemetry: Host vs Router */}
        <div className="grid grid-cols-[1fr_auto_1fr] items-center gap-2.5 font-mono">
          <div className="flex flex-col gap-0.5 min-w-0">
            <span className="text-[0.625rem] text-[var(--text-muted)] font-sans uppercase font-semibold tracking-wider">
              Host
            </span>
            <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
              <span className="flex items-center gap-1">
                <ArrowDown
                  className={`w-3 h-3 transition-colors ${
                    downloadSpeed > 1024 ? 'text-[var(--accent)]' : 'text-[var(--text-faint)]'
                  }`}
                />
                <span
                  className={`tabular-nums font-semibold transition-colors ${
                    downloadSpeed > 1024 ? 'text-[var(--accent)]' : 'text-[var(--text-secondary)]'
                  }`}
                >
                  {formatSpeed(downloadSpeed)}
                </span>
              </span>
              <span className="flex items-center gap-1">
                <ArrowUp
                  className={`w-3 h-3 transition-colors ${
                    uploadSpeed > 1024 ? 'text-[var(--upload-color)]' : 'text-[var(--text-faint)]'
                  }`}
                />
                <span
                  className={`tabular-nums font-semibold transition-colors ${
                    uploadSpeed > 1024
                      ? 'text-[var(--upload-color)]'
                      : 'text-[var(--text-secondary)]'
                  }`}
                >
                  {formatSpeed(uploadSpeed)}
                </span>
              </span>
            </div>
          </div>

          <div className="w-px h-7 bg-[var(--border-subtle)]" />

          <div
            className="flex flex-col gap-0.5 min-w-0"
            title={
              isRouterConnected
                ? `${routerStats.identity || 'MikroTik'} (${routerStats.wan_interface})`
                : routerStats.last_error || 'Router unreachable'
            }
          >
            <div className="flex items-center gap-1.5">
              <span
                className={`w-1.5 h-1.5 rounded-full ${
                  isRouterConnected
                    ? 'bg-[var(--accent)] shadow-[var(--accent-glow)] animate-breathe'
                    : 'bg-[var(--warning)]'
                }`}
              />
              <span
                className={`text-[0.625rem] font-sans uppercase font-semibold tracking-wider ${
                  isRouterConnected ? 'text-[var(--accent)]' : 'text-[var(--warning)]'
                }`}
              >
                Router
              </span>
            </div>

            {isRouterConnected ? (
              <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
                <span className="flex items-center gap-1">
                  <ArrowDown
                    className={`w-3 h-3 transition-colors ${
                      routerStats.download_speed > 1024
                        ? 'text-[var(--accent)]'
                        : 'text-[var(--text-faint)]'
                    }`}
                  />
                  <span
                    className={`tabular-nums font-semibold transition-colors ${
                      routerStats.download_speed > 1024
                        ? 'text-[var(--accent)]'
                        : 'text-[var(--text-secondary)]'
                    }`}
                  >
                    {formatSpeed(routerStats.download_speed)}
                  </span>
                </span>
                <span className="flex items-center gap-1">
                  <ArrowUp
                    className={`w-3 h-3 transition-colors ${
                      routerStats.upload_speed > 1024
                        ? 'text-[var(--upload-color)]'
                        : 'text-[var(--text-faint)]'
                    }`}
                  />
                  <span
                    className={`tabular-nums font-semibold transition-colors ${
                      routerStats.upload_speed > 1024
                        ? 'text-[var(--upload-color)]'
                        : 'text-[var(--text-secondary)]'
                    }`}
                  >
                    {formatSpeed(routerStats.upload_speed)}
                  </span>
                </span>
              </div>
            ) : (
              <span className="text-[0.6875rem] font-mono text-[var(--warning)] truncate">
                Offline
              </span>
            )}
          </div>
        </div>

        {/* Sub-bar */}
        <div className="flex items-center justify-between gap-2 text-[0.6875rem] font-mono text-[var(--text-muted)] border-t border-[var(--border-subtle)] pt-1.5">
          <div className="flex items-center gap-1.5 min-w-0">
            <span>Session</span>
            <span className="text-[var(--text-primary)] font-medium tabular-nums truncate">
              {formatBytes(sessionTotal)}
            </span>
          </div>
          <div className="flex items-center gap-2 flex-shrink-0">
            <span className="text-[0.65625rem]" title="MikroTik WAN interface">
              WAN {routerStats.wan_interface || 'ether1'}
            </span>
            <span className="text-[var(--text-faint)]">•</span>
            <span className="text-[0.65625rem] font-medium text-[var(--accent)] bg-[var(--accent-tint)] border border-[var(--accent-border)] px-1.5 py-0.5 rounded-md">
              {activeCount} active
            </span>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="mx-3.5 mt-3 px-4 py-3 rounded-xl bg-[var(--bg-surface)] border border-[var(--border-default)] shadow-[var(--card-shadow)] flex flex-wrap items-center justify-between gap-2 select-none">
      <div className="flex items-center gap-3.5 font-mono text-[0.8125rem] min-w-0">
        <div className="flex items-center gap-1.5">
          <ArrowDown
            className={`w-3.5 h-3.5 transition-colors flex-shrink-0 ${
              downloadSpeed > 1024 ? 'text-[var(--accent)]' : 'text-[var(--text-faint)]'
            }`}
          />
          <span
            className={`tabular-nums font-semibold transition-colors ${
              downloadSpeed > 1024 ? 'text-[var(--accent)]' : 'text-[var(--text-secondary)]'
            }`}
          >
            {formatSpeed(downloadSpeed)}
          </span>
        </div>

        <div className="w-px h-4 bg-[var(--border-default)]" />

        <div className="flex items-center gap-1.5">
          <ArrowUp
            className={`w-3.5 h-3.5 transition-colors flex-shrink-0 ${
              uploadSpeed > 1024 ? 'text-[var(--upload-color)]' : 'text-[var(--text-faint)]'
            }`}
          />
          <span
            className={`tabular-nums font-semibold transition-colors ${
              uploadSpeed > 1024 ? 'text-[var(--upload-color)]' : 'text-[var(--text-secondary)]'
            }`}
          >
            {formatSpeed(uploadSpeed)}
          </span>
        </div>
      </div>

      <div className="flex items-center gap-2 font-mono text-[0.6875rem] text-[var(--text-muted)] flex-shrink-0">
        <span className="text-[var(--text-primary)] font-medium tabular-nums">
          {formatBytes(sessionTotal)}
        </span>
        <span className="text-[var(--text-faint)]">•</span>
        <span className="text-[0.65625rem] font-medium text-[var(--accent)] bg-[var(--accent-tint)] border border-[var(--accent-border)] px-2 py-0.5 rounded-md">
          {activeCount} active
        </span>
      </div>
    </div>
  );
});
