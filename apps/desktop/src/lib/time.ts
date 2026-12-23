// Time labels (DASHBOARD §6.4). Each card shows one time; the absolute value is in its tooltip.
// Words and date formats come from the selected language (see src/i18n).
import { useEffect, useState } from 'react';

import type { I18n } from '../i18n';

const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** "14:16" / "2:16 PM" */
export function clock(i18n: I18n, at: number): string {
  return i18n.clock(at);
}

/** "10 Ara 2026 14:16" / "Dec 10, 2026, 2:16 PM" */
export function absolute(i18n: I18n, at: number): string {
  return i18n.dateTime(at);
}

function startOfDay(at: number): number {
  const date = new Date(at);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/** "40 sn önce" / "40s ago", "12 dk önce", "3 sa önce", "dün 18:05" / "yesterday 6:05 PM", "3 Ara 18:05". */
export function relative(i18n: I18n, at: number, now: number): string {
  const { t } = i18n;
  const elapsed = Math.max(0, now - at);
  if (elapsed < MINUTE) return t('time.agoSeconds', { n: Math.floor(elapsed / SECOND) });
  if (elapsed < HOUR) return t('time.agoMinutes', { n: Math.floor(elapsed / MINUTE) });
  const today = startOfDay(now);
  if (at >= today) return t('time.agoHours', { n: Math.floor(elapsed / HOUR) });
  if (at >= today - DAY) return t('time.yesterday', { time: i18n.clock(at) });
  return t('time.dayAt', { day: i18n.day(at), time: i18n.clock(at) });
}

/** Time spent in a state: "40 sn", "12 dk", "2 sa 5 dk", "3 gün" / "40s", "12m", "2h 5m", "3d". */
export function duration(i18n: I18n, from: number, now: number): string {
  const { t } = i18n;
  const elapsed = Math.max(0, now - from);
  if (elapsed < MINUTE) return t('time.seconds', { n: Math.floor(elapsed / SECOND) });
  if (elapsed < HOUR) return t('time.minutes', { n: Math.floor(elapsed / MINUTE) });
  if (elapsed < DAY) {
    const hours = Math.floor(elapsed / HOUR);
    const minutes = Math.floor((elapsed % HOUR) / MINUTE);
    return minutes > 0 ? t('time.hoursMinutes', { hours, minutes }) : t('time.hours', { n: hours });
  }
  return t('time.days', { n: Math.floor(elapsed / DAY) });
}

/** Time left until `at`: "45 dk", "1 sa 24 dk", "3 gün 4 sa" / "45m", "1h 24m", "3d 4h". */
export function until(i18n: I18n, at: number, now: number): string {
  const { t } = i18n;
  // Rounded up to a whole minute: "0 minutes" would say it already happened.
  const left = Math.max(1, Math.ceil((at - now) / MINUTE)) * MINUTE;
  if (left < DAY) return duration(i18n, 0, left);
  const days = Math.floor(left / DAY);
  const hours = Math.floor((left % DAY) / HOUR);
  return hours > 0 ? t('time.daysHours', { days, hours }) : t('time.days', { n: days });
}

/** Current time, refreshed on an interval so relative labels stay correct. */
export function useNow(intervalMs = 30 * SECOND): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), intervalMs);
    return () => window.clearInterval(timer);
  }, [intervalMs]);
  return now;
}
