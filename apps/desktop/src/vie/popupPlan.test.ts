import { describe, expect, it } from 'vitest';

import popupRs from '../../src-tauri/src/popup.rs?raw';
import { CLIPS } from './director';
import {
  PANEL_START_PX,
  POPUP_VIE_LEFT,
  POPUP_VIE_TOP,
  panelBox,
  panelOffsetPx,
  popupOrtho,
  pullsPanel,
} from './popupPlan';
import vieData from './vieData.json';

const PANEL = vieData.panel;

function rustConst(name: string): number {
  const match = new RegExp(`const ${name}: f64 = ([0-9.]+);`).exec(popupRs);
  if (!match?.[1]) throw new Error(`${name} not found in popup.rs`);
  return Number(match[1]);
}

describe('popup geometry', () => {
  it('uses the same strip sizes as the backend window', () => {
    expect(rustConst('VIE_LEFT')).toBe(POPUP_VIE_LEFT);
    expect(rustConst('VIE_TOP')).toBe(POPUP_VIE_TOP);
  });

  it('pulls the panel only for question and otherAttention', () => {
    expect(pullsPanel('question')).toBe(true);
    expect(pullsPanel('otherAttention')).toBe(true);
    expect(pullsPanel('permission')).toBe(false);
    expect(pullsPanel('readyToReview')).toBe(false);
  });

  it('follows the manifest track during A02 and rests at zero after it', () => {
    expect(PANEL_START_PX).toBe(PANEL.offsetPx[0]);
    expect(panelOffsetPx(CLIPS.pullIn, 0)).toBe(PANEL.offsetPx[0]);
    expect(panelOffsetPx(CLIPS.pullIn, -1)).toBe(PANEL.offsetPx[0]);
    const half = (PANEL.offsetPx[10]! + PANEL.offsetPx[11]!) / 2;
    expect(panelOffsetPx(CLIPS.pullIn, 10.5 / vieData.fps)).toBeCloseTo(half, 6);
    expect(panelOffsetPx(CLIPS.pullIn, 100)).toBe(0);
    expect(panelOffsetPx(CLIPS.pullHold, 0)).toBe(0);
    expect(panelOffsetPx(null, 0)).toBe(0);
  });

  it('keeps the pull inside the window: small overshoot, settles on zero', () => {
    // The manifest pulls in two tugs with a small anticipation and a soft overshoot past rest.
    let min = Infinity;
    let max = -Infinity;
    for (let f = 0; f < PANEL.offsetPx.length; f += 0.25) {
      const offset = panelOffsetPx(CLIPS.pullIn, f / vieData.fps);
      min = Math.min(min, offset);
      max = Math.max(max, offset);
    }
    expect(max).toBe(PANEL_START_PX);
    expect(min).toBeGreaterThan(-12);
    expect(PANEL.offsetPx.at(-1)).toBe(0);
  });

  it('puts the panel resting edge at the strip boundary in Vie space', () => {
    const ortho = popupOrtho(556, 152);
    const m = PANEL.mPerPx;
    // Pixel x = 184 (the panel's left edge) maps to restEdge metres.
    expect(ortho.left + POPUP_VIE_LEFT * m).toBeCloseTo(PANEL.restEdge, 9);
    expect(ortho.right - ortho.left).toBeCloseTo(556 * m, 9);
    expect(ortho.top - ortho.bottom).toBeCloseTo(152 * m, 9);
    expect(ortho.bottom).toBeCloseTo(-0.02, 9);
  });

  it('places the occluder over the panel and moves it with the offset', () => {
    const m = PANEL.mPerPx;
    const rest = panelBox(0, 372, 124);
    expect(rest.x - rest.width / 2).toBeCloseTo(PANEL.restEdge, 9);
    expect(rest.width).toBeCloseTo(372 * m, 9);
    expect(rest.height).toBeCloseTo(124 * m, 9);
    expect(rest.y - rest.height / 2).toBeCloseTo(-0.02, 9);
    expect(rest.depth).toBe(PANEL.thickness);
    const moved = panelBox(100, 372, 124);
    expect(moved.x - rest.x).toBeCloseTo(100 * m, 9);
  });
});
