// Width of a resizable side panel (KL-014G.2 item 25). Only the chosen width in CSS pixels is
// stored, per panel, in this window's localStorage; pointer positions are never kept.

export interface WidthRange {
  min: number;
  max: number;
  initial: number;
}

/** Keyboard steps of the resize handle. */
export const WIDTH_STEP = 16;
export const WIDTH_STEP_LARGE = 64;

export function clampWidth(width: number, range: WidthRange): number {
  if (!Number.isFinite(width)) return range.initial;
  return Math.min(range.max, Math.max(range.min, Math.round(width)));
}

export function readWidth(key: string, range: WidthRange): number {
  let raw: string | null;
  try {
    raw = window.localStorage.getItem(key);
  } catch {
    return range.initial; // Storage may be unavailable; the panel keeps its usual width.
  }
  if (raw === null || !/^\d{1,5}$/.test(raw)) return range.initial;
  return clampWidth(Number(raw), range);
}

export function storeWidth(key: string, width: number): void {
  try {
    window.localStorage.setItem(key, String(width));
  } catch {
    // Not persisted; the width still applies until the panel closes.
  }
}

/**
 * The width a key on the handle asks for, or null for other keys. The handle sits on the panel's
 * left edge, so Left widens the panel and Right narrows it; Shift takes bigger steps.
 */
export function keyedWidth(
  key: string,
  shift: boolean,
  width: number,
  range: WidthRange,
): number | null {
  const step = shift ? WIDTH_STEP_LARGE : WIDTH_STEP;
  switch (key) {
    case 'ArrowLeft':
      return clampWidth(width + step, range);
    case 'ArrowRight':
      return clampWidth(width - step, range);
    case 'Home':
      return range.min;
    case 'End':
      return range.max;
    default:
      return null;
  }
}
