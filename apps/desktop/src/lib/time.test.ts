import { describe, expect, it } from 'vitest';

import { MINUTE, NOW } from '../test/factories';
import { clock, duration, relative } from './time';

const HOUR = 60 * MINUTE;

describe('relative', () => {
  it('counts seconds, minutes and hours today', () => {
    expect(relative(NOW - 40_000, NOW)).toBe('40 sn önce');
    expect(relative(NOW - 12 * MINUTE, NOW)).toBe('12 dk önce');
    expect(relative(NOW - 3 * HOUR, NOW)).toBe('3 sa önce');
  });

  it('names yesterday and older days with a clock time', () => {
    const yesterday = new Date(2026, 11, 9, 18, 5).getTime();
    expect(relative(yesterday, NOW)).toBe(`dün ${clock(yesterday)}`);
    const older = new Date(2026, 11, 3, 18, 5).getTime();
    expect(relative(older, NOW)).toMatch(/^3 Ara 18:05$/);
  });

  it('never shows a negative time for a clock skew', () => {
    expect(relative(NOW + 5000, NOW)).toBe('0 sn önce');
  });
});

describe('duration', () => {
  it('formats the time spent in a state', () => {
    expect(duration(NOW - 40_000, NOW)).toBe('40 sn');
    expect(duration(NOW - 12 * MINUTE, NOW)).toBe('12 dk');
    expect(duration(NOW - 2 * HOUR - 5 * MINUTE, NOW)).toBe('2 sa 5 dk');
    expect(duration(NOW - 2 * HOUR, NOW)).toBe('2 sa');
    expect(duration(NOW - 3 * 24 * HOUR, NOW)).toBe('3 gün');
  });
});

describe('clock', () => {
  it('uses the 24-hour Turkish format', () => {
    expect(clock(new Date(2026, 11, 10, 14, 16).getTime())).toBe('14:16');
  });
});
