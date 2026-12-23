import { afterEach, describe, expect, it } from 'vitest';

import { clampWidth, keyedWidth, readWidth, storeWidth, type WidthRange } from './panelWidth';

const RANGE: WidthRange = { min: 360, max: 720, initial: 400 };

describe('panel width', () => {
  afterEach(() => window.localStorage.clear());

  it('clamps and rounds, and falls back for a non-finite width', () => {
    expect(clampWidth(100, RANGE)).toBe(360);
    expect(clampWidth(9000, RANGE)).toBe(720);
    expect(clampWidth(500.6, RANGE)).toBe(501);
    expect(clampWidth(Number.NaN, RANGE)).toBe(400);
  });

  it('reads back a stored width, clamped, and ignores anything else', () => {
    expect(readWidth('w', RANGE)).toBe(400);
    storeWidth('w', 512);
    expect(readWidth('w', RANGE)).toBe(512);
    window.localStorage.setItem('w', '99999');
    expect(readWidth('w', RANGE)).toBe(720);
    for (const raw of ['', '-5', '4e2', '400px', ' 400']) {
      window.localStorage.setItem('w', raw);
      expect(readWidth('w', RANGE)).toBe(400);
    }
  });

  it('maps the handle keys, Left widening and Right narrowing', () => {
    expect(keyedWidth('ArrowLeft', false, 400, RANGE)).toBe(416);
    expect(keyedWidth('ArrowLeft', true, 400, RANGE)).toBe(464);
    expect(keyedWidth('ArrowRight', false, 400, RANGE)).toBe(384);
    expect(keyedWidth('ArrowRight', true, 400, RANGE)).toBe(360);
    expect(keyedWidth('Home', false, 500, RANGE)).toBe(360);
    expect(keyedWidth('End', false, 500, RANGE)).toBe(720);
    expect(keyedWidth('Enter', false, 500, RANGE)).toBeNull();
  });
});
