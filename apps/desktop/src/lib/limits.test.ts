import { afterEach, describe, expect, it } from 'vitest';

import type { LimitNoticeView } from '../api/types';
import { getI18n, setLanguagePreference } from '../i18n';
import {
  hasEnded,
  limitTone,
  noticeText,
  periodName,
  remaining,
  remainingText,
  resetText,
} from './limits';

const NOW = new Date(2026, 11, 10, 14, 0, 0).getTime();
const MINUTE = 60_000;

afterEach(() => setLanguagePreference('tr'));

const notice = (overrides: Partial<LimitNoticeView> = {}): LimitNoticeView => ({
  kind: 'limitWarning',
  provider: 'codex',
  account: null,
  periodMinutes: 300,
  used: 8200,
  resetsAt: null,
  ...overrides,
});

describe('plan limit texts', () => {
  it('never rounds up what is left, and a little left never reads as nothing', () => {
    const i18n = getI18n();
    expect(remainingText(i18n, 0)).toBe('%100');
    expect(remainingText(i18n, 1)).toBe('%99');
    expect(remainingText(i18n, 8250)).toBe('%17');
    expect(remainingText(i18n, 9950)).toBe('%0,5');
    expect(remainingText(i18n, 9999)).toBe('%0,1');
    expect(remainingText(i18n, 10_000)).toBe('%0');
    expect(remaining(8250)).toBeCloseTo(0.175);
  });

  it('changes tone at the levels of the notices', () => {
    expect([7499, 7500, 8999, 9000].map(limitTone)).toEqual(['normal', 'low', 'low', 'critical']);
  });

  it('names the periods in both languages', () => {
    const names = () => [300, 10_080, 43_200, 90].map((n) => periodName(getI18n(), n));
    expect(names()).toEqual(['5 saatlik', 'Haftalık', '30 günlük', '90 dakikalık']);
    setLanguagePreference('en');
    expect(names()).toEqual(['5-hour', 'Weekly', '30-day', '90-minute']);
  });

  it('writes a notice, with the account only when there are several', () => {
    expect(noticeText(getI18n(), notice())).toBe('5 saatlik limit: %18 kaldı');
    expect(noticeText(getI18n(), notice({ account: 2 }))).toBe(
      'Hesap 2 · 5 saatlik limit: %18 kaldı',
    );
    setLanguagePreference('en');
    expect(noticeText(getI18n(), notice())).toBe('5-hour limit: 18% left');
  });

  it('says when a limit resets only while that time is still ahead', () => {
    const at = (resetsAt: number | null) => resetText(getI18n(), { resetsAt }, NOW);
    expect(at(NOW + 84 * MINUTE)).toBe('1 sa 24 dk sonra yenilenir');
    expect(at(NOW + (3 * 24 + 5) * 60 * MINUTE)).toBe('3 gün 5 sa sonra yenilenir');
    expect(at(NOW)).toBeNull();
    expect(at(null)).toBeNull();
    expect(hasEnded({ resetsAt: NOW }, NOW)).toBe(true);
    expect(hasEnded({ resetsAt: null }, NOW)).toBe(false);
  });
});
