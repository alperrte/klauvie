/*
 * Popup geometry and timing (KL-014G). The popup window is larger than its panel: Vie stands in a
 * transparent strip on the panel's left and above it. These numbers must match `popup.rs`.
 *
 * Vie's plane uses the A02 manifest's scale (`panel.mPerPx`): one popup pixel is that many metres,
 * so the DOM panel and Vie's paw meet at the same place on screen. The panel's travel during A02
 * comes from the manifest too (`panel.offsetPx`, one value per frame), driven by Vie's own clip time
 * so hover fast-forward and slow machines keep both in step.
 */
import type { CenterKind } from '../api/types';
import { CLIPS, noticeEntry } from './director';
import vieData from './vieData.json';

/** Transparent strip left of the panel, in logical pixels (`popup.rs` VIE_LEFT). */
export const POPUP_VIE_LEFT = 184;
/** Transparent strip above the panel, in logical pixels (`popup.rs` VIE_TOP). */
export const POPUP_VIE_TOP = 28;

const PANEL = vieData.panel;
const FPS = vieData.fps;
/** The panel's bottom edge in Vie's space (three.js y), from the A02 contact check. */
const PANEL_BOTTOM_M = -0.02;

/** True when this kind enters with A02: Vie flies in and pulls the panel onto the screen. */
export function pullsPanel(kind: CenterKind): boolean {
  return noticeEntry(kind).enter === CLIPS.pullIn;
}

/** Where the panel starts before the pull (pixels to the right of its resting place). */
export const PANEL_START_PX = PANEL.offsetPx[0] ?? 0;

/**
 * The panel's horizontal offset in pixels at `seconds` into `clip`. Zero for any clip but A02's
 * entrance; holds the first value before it and settles on the last one after it.
 */
export function panelOffsetPx(clip: string | null, seconds: number): number {
  if (clip !== CLIPS.pullIn) return 0;
  const track = PANEL.offsetPx;
  const frame = Math.max(0, seconds * FPS);
  const i = Math.floor(frame);
  if (i >= track.length - 1) return track[track.length - 1] ?? 0;
  const a = track[i] ?? 0;
  const b = track[i + 1] ?? a;
  return a + (b - a) * (frame - i);
}

/** Orthographic frame for a canvas covering the whole popup window (`width` × `height` px). */
export function popupOrtho(
  width: number,
  height: number,
): {
  left: number;
  right: number;
  top: number;
  bottom: number;
} {
  const m = PANEL.mPerPx;
  // Vie's centre sits restEdge metres left of the panel's resting left edge.
  const centre = POPUP_VIE_LEFT - PANEL.restEdge / m;
  return {
    left: -centre * m,
    right: (width - centre) * m,
    bottom: PANEL_BOTTOM_M,
    top: PANEL_BOTTOM_M + height * m,
  };
}

/** The panel's box in Vie's space, for the depth-only occluder that hides Vie's body behind it. */
export function panelBox(
  offsetPx: number,
  widthPx: number,
  heightPx: number,
): {
  x: number;
  y: number;
  z: number;
  width: number;
  height: number;
  depth: number;
} {
  const m = PANEL.mPerPx;
  const width = widthPx * m;
  const height = heightPx * m;
  const left = PANEL.restEdge + offsetPx * m;
  return {
    x: left + width / 2,
    y: PANEL_BOTTOM_M + height / 2,
    // The panel spans backY..frontY around Vie's plane (Blender y, mirrored into three.js z).
    z: 0,
    width,
    height,
    depth: PANEL.thickness,
  };
}
