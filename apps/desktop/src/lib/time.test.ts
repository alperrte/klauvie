import { describe, expect, it } from 'vitest';

import { i18nFor } from '../i18n';
import { MINUTE, NOW } from '../test/factories';
import { clock, duration, relative } from './time';

const HOUR = 60 * MINUTE;
const tr = i18nFor('tr');

describe('relative', () => {
  it('counts seconds, minutes and hours today', () => {
    expect(relative(tr, NOW - 40_000, NOW)).toBe('40 sn önce');
    expect(relative(tr, NOW - 12 * MINUTE, NOW)).toBe('12 dk önce');
    expect(relative(tr, NOW - 3 * HOUR, NOW)).toBe('3 sa önce');
  });

  it('names yesterday and older days with a clock time', () => {
    const yesterday = new Date(2026, 11, 9, 18, 5).getTime();
    expect(relative(tr, yesterday, NOW)).toBe(`dün ${clock(tr, yesterday)}`);
    const older = new Date(2026, 11, 3, 18, 5).getTime();
    expect(relative(tr, older, NOW)).toMatch(/^3 Ara 18:05$/);
  });

  it('never shows a negative time for a clock skew', () => {
    expect(relative(tr, NOW + 5000, NOW)).toBe('0 sn önce');
  });
});

describe('duration', () => {
  it('formats the time spent in a state', () => {
    expect(duration(tr, NOW - 40_000, NOW)).toBe('40 sn');
    expect(duration(tr, NOW - 12 * MINUTE, NOW)).toBe('12 dk');
    expect(duration(tr, NOW - 2 * HOUR - 5 * MINUTE, NOW)).toBe('2 sa 5 dk');
    expect(duration(tr, NOW - 2 * HOUR, NOW)).toBe('2 sa');
    expect(duration(tr, NOW - 3 * 24 * HOUR, NOW)).toBe('3 gün');
  });
});

describe('clock', () => {
  it('uses the 24-hour Turkish format', () => {
    expect(clock(tr, new Date(2026, 11, 10, 14, 16).getTime())).toBe('14:16');
  });
});
