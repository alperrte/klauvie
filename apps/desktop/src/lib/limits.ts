// How plan limits read in the UI: names, what is left, and when a value stopped being current.
// Pure functions; a fact the provider did not give is never filled in.
import type { AccountUsageView, LimitKind, LimitNoticeView, ProviderUsageView } from '../api/types';
import type { I18n, MessageKey } from '../i18n';
import { until } from './time';

const FULL = 10_000;
const HOUR_MINUTES = 60;
const DAY_MINUTES = 24 * HOUR_MINUTES;
const WEEK_MINUTES = 7 * DAY_MINUTES;

/** A reading older than this is shown as the last known one. */
export const CURRENT_FOR_MS = 60 * 60_000;

/** What happened, naming the provider ("Codex limiti azalıyor"). */
export const LIMIT_TITLE = {
  limitWarning: 'limits.notice.warning',
  limitReached: 'limits.notice.reached',
  limitRenewed: 'limits.notice.renewed',
} as const satisfies Record<LimitKind, MessageKey>;

export type LimitTone = 'normal' | 'low' | 'critical';

/** The same levels as the notices: 75 % and 90 % used. */
export function limitTone(used: number): LimitTone {
  if (used >= 9_000) return 'critical';
  return used >= 7_500 ? 'low' : 'normal';
}

/** What is left, 0..1. */
export function remaining(used: number): number {
  return Math.min(FULL, Math.max(0, FULL - used)) / FULL;
}

/**
 * "%82" / "82%". Rounded down, so it never promises more than there is; the last percent keeps one
 * decimal, so a little left never reads as nothing left.
 */
export function remainingText(i18n: I18n, used: number): string {
  const left = Math.min(FULL, Math.max(0, FULL - used));
  if (left > 0 && left < 100) return i18n.percent(Math.max(1, Math.floor(left / 10)) / 1000, 1);
  return i18n.percent(Math.floor(left / 100) / 100);
}

/** "5 saatlik", "Haftalık" / "5-hour", "Weekly". */
export function periodName(i18n: I18n, minutes: number): string {
  const { t } = i18n;
  if (minutes === WEEK_MINUTES) return t('limits.period.week');
  if (minutes % DAY_MINUTES === 0) return t('limits.period.days', { n: minutes / DAY_MINUTES });
  if (minutes % HOUR_MINUTES === 0) return t('limits.period.hours', { n: minutes / HOUR_MINUTES });
  return t('limits.period.minutes', { n: minutes });
}

/** True once the period ended: what was left in it says nothing about the new one. */
export function hasEnded(window: { resetsAt: number | null }, now: number): boolean {
  return window.resetsAt !== null && window.resetsAt <= now;
}

/** The values are the last known ones, not necessarily today's truth. */
export function isLastKnown(
  usage: ProviderUsageView,
  account: AccountUsageView,
  now: number,
): boolean {
  return (
    usage.gap !== null ||
    now - account.readAt > CURRENT_FOR_MS ||
    account.windows.some((window) => hasEnded(window, now))
  );
}

/** "Hesap 2 · 5 saatlik limit: %18 kaldı" */
export function noticeText(i18n: I18n, notice: LimitNoticeView): string {
  const { t } = i18n;
  const text = t('limits.sentence', {
    period: periodName(i18n, notice.periodMinutes),
    left: remainingText(i18n, notice.used),
  });
  if (notice.account === null) return text;
  return `${t('limits.account', { n: notice.account })} · ${text}`;
}

/** "1 sa 24 dk sonra yenilenir", or null when the provider gave no time or it has passed. */
export function resetText(
  i18n: I18n,
  window: { resetsAt: number | null },
  now: number,
): string | null {
  if (window.resetsAt === null || hasEnded(window, now)) return null;
  return i18n.t('limits.resets', { time: until(i18n, window.resetsAt, now) });
}
