// Time labels (DASHBOARD §6.4). Each card shows one time; the absolute value is in its tooltip.
import { useEffect, useState } from 'react';

const LOCALE = 'tr-TR';
const SECOND = 1000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const clockFormat = new Intl.DateTimeFormat(LOCALE, { hour: '2-digit', minute: '2-digit' });
const dayFormat = new Intl.DateTimeFormat(LOCALE, { day: 'numeric', month: 'short' });
const fullFormat = new Intl.DateTimeFormat(LOCALE, {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
});

/** "14:16" */
export function clock(at: number): string {
  return clockFormat.format(at);
}

/** "10 Ara 2026 14:16" */
export function absolute(at: number): string {
  return fullFormat.format(at);
}

function startOfDay(at: number): number {
  const date = new Date(at);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/** "40 sn önce", "12 dk önce", "3 sa önce", "dün 18:05", "3 Ara 18:05". */
export function relative(at: number, now: number): string {
  const elapsed = Math.max(0, now - at);
  if (elapsed < MINUTE) return `${Math.floor(elapsed / SECOND)} sn önce`;
  if (elapsed < HOUR) return `${Math.floor(elapsed / MINUTE)} dk önce`;
  const today = startOfDay(now);
  if (at >= today) return `${Math.floor(elapsed / HOUR)} sa önce`;
  if (at >= today - DAY) return `dün ${clock(at)}`;
  return `${dayFormat.format(at)} ${clock(at)}`;
}

/** Time spent in a state: "40 sn", "12 dk", "2 sa 5 dk", "3 gün". */
export function duration(from: number, now: number): string {
  const elapsed = Math.max(0, now - from);
  if (elapsed < MINUTE) return `${Math.floor(elapsed / SECOND)} sn`;
  if (elapsed < HOUR) return `${Math.floor(elapsed / MINUTE)} dk`;
  if (elapsed < DAY) {
    const hours = Math.floor(elapsed / HOUR);
    const minutes = Math.floor((elapsed % HOUR) / MINUTE);
    return minutes > 0 ? `${hours} sa ${minutes} dk` : `${hours} sa`;
  }
  return `${Math.floor(elapsed / DAY)} gün`;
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
