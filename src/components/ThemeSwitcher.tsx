import React, { memo } from 'react';
import { Moon, Sun, Monitor } from 'lucide-react';
import { ThemeMode } from '../utils/theme';

interface ThemeSwitcherProps {
  mode: ThemeMode;
  onChange: (mode: ThemeMode) => void;
}

const OPTIONS: { id: ThemeMode; label: string; icon: React.FC<{ className?: string }> }[] = [
  { id: 'dark', label: 'Theme: Dark', icon: Moon },
  { id: 'light', label: 'Theme: Light', icon: Sun },
  { id: 'auto', label: 'Theme: Auto (System)', icon: Monitor },
];

export const ThemeSwitcher: React.FC<ThemeSwitcherProps> = memo(({ mode, onChange }) => {
  return (
    <div
      role="group"
      aria-label="Theme"
      className="flex items-center p-[2px] rounded-md bg-[var(--bg-base)] border border-[var(--border-default)] no-drag"
    >
      {OPTIONS.map(({ id, label, icon: Icon }) => {
        const isActive = mode === id;
        return (
          <button
            key={id}
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onChange(id);
            }}
            aria-pressed={isActive}
            title={label}
            className={`w-[20px] h-[20px] rounded-[4px] flex items-center justify-center transition-all duration-150 active:scale-95 ${
              isActive
                ? 'bg-[var(--bg-surface)] text-[var(--accent)] shadow-sm border border-[var(--border-default)]'
                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)] border border-transparent'
            }`}
          >
            <Icon className="w-[12px] h-[12px]" />
          </button>
        );
      })}
    </div>
  );
});
