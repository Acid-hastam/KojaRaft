import { useState, useEffect, useCallback, useRef } from 'react';

export const UI_SCALE_STORAGE_KEY = 'kojaraft-ui-scale';
export const MIN_UI_SCALE = 0.8;
export const MAX_UI_SCALE = 1.35;
export const UI_SCALE_STEP = 0.05;

function clampScale(val: number): number {
  const rounded = Math.round(val / UI_SCALE_STEP) * UI_SCALE_STEP;
  return Number(Math.min(MAX_UI_SCALE, Math.max(MIN_UI_SCALE, rounded)).toFixed(2));
}

function getStoredScale(): number {
  try {
    const raw = window.localStorage.getItem(UI_SCALE_STORAGE_KEY);
    if (raw) {
      const parsed = parseFloat(raw);
      if (Number.isFinite(parsed)) {
        return clampScale(parsed);
      }
    }
  } catch {
    // Ignore storage access errors
  }
  return 1.0;
}

function applyRootFontSize(scale: number): void {
  document.documentElement.style.fontSize = `${16 * scale}px`;
}

export function useUiScale() {
  const [uiScale, setUiScale] = useState<number>(() => getStoredScale());
  const [showZoomToast, setShowZoomToast] = useState(false);
  const toastTimerRef = useRef<number | null>(null);

  useEffect(() => {
    applyRootFontSize(uiScale);
  }, [uiScale]);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    };
  }, []);

  const updateScale = useCallback((updater: (prev: number) => number) => {
    setUiScale((prev) => {
      const next = clampScale(updater(prev));
      try {
        window.localStorage.setItem(UI_SCALE_STORAGE_KEY, String(next));
      } catch {
        // Ignore storage errors
      }
      applyRootFontSize(next);
      return next;
    });

    setShowZoomToast(true);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => {
      setShowZoomToast(false);
    }, 1250);
  }, []);

  const resetScale = useCallback(() => {
    updateScale(() => 1.0);
  }, [updateScale]);

  useEffect(() => {
    const handleWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      if (e.deltaY === 0) return;
      const dir = e.deltaY < 0 ? 1 : -1;
      updateScale((prev) => prev + dir * UI_SCALE_STEP);
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (!e.ctrlKey && !e.metaKey) return;
      if (e.key === '=' || e.key === '+') {
        e.preventDefault();
        updateScale((prev) => prev + UI_SCALE_STEP);
      } else if (e.key === '-') {
        e.preventDefault();
        updateScale((prev) => prev - UI_SCALE_STEP);
      } else if (e.key === '0') {
        e.preventDefault();
        updateScale(() => 1.0);
      }
    };

    window.addEventListener('wheel', handleWheel, { passive: false });
    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('wheel', handleWheel);
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [updateScale]);

  return {
    uiScale,
    zoomPercent: Math.round(uiScale * 100),
    showZoomToast,
    resetScale,
  };
}
