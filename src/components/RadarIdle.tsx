import React from 'react';
import { Radio } from 'lucide-react';

interface RadarIdleProps {
  message?: string;
  subMessage?: string;
}

export const RadarIdle: React.FC<RadarIdleProps> = ({
  message = 'No traffic',
  subMessage = 'Waiting for network activity',
}) => {
  return (
    <div className="flex-1 flex flex-col items-center justify-center p-8 select-none animate-fadeIn">
      {/* Concentric Radar Rings */}
      <div className="relative flex items-center justify-center w-28 h-28">
        <div className="absolute inset-0 rounded-full border border-[var(--accent-border)] opacity-35 radar-wave-3" />
        <div className="absolute inset-3 rounded-full border border-[var(--accent-border)] opacity-50 radar-wave-2" />
        <div className="absolute inset-6 rounded-full border border-[var(--accent-border)] opacity-70 radar-wave-1" />

        <div className="relative z-10 w-11 h-11 rounded-full bg-[var(--bg-surface)] border border-[var(--accent-border)] flex items-center justify-center shadow-[var(--card-shadow)]">
          <Radio className="w-4 h-4 text-[var(--accent)]" />
        </div>
      </div>

      <div className="mt-3 text-center">
        <h4 className="text-[13px] font-semibold text-[var(--text-primary)] font-sans">
          {message}
        </h4>
        <p className="mt-1 text-[11.5px] text-[var(--text-muted)] font-sans max-w-[230px]">
          {subMessage}
        </p>
      </div>
    </div>
  );
};
