// Notification centre helpers (KL-011): filters, date ranges, day groups and the sidebar badge.
// Pure functions: no I/O, and the clock is always passed in.
import type {
  CenterFilterInput,
  CenterItem,
  CenterKind,
  CenterStatus,
  NotificationCountView,
  NotificationKind,
  ProviderFilter,
} from '../api/types';
import type { I18n } from '../i18n';

export type DatePreset = 'any' | 'today' | 'yesterday' | 'week' | 'month';

export const DATE_PRESETS: readonly DatePreset[] = ['any', 'today', 'yesterday', 'week', 'month'];
export const CENTER_STATUSES: readonly CenterStatus[] = ['all', 'unread', 'read', 'dismissed'];
export const CENTER_KINDS: readonly CenterKind[] = [
  'question',
  'permission',
  'otherAttention',
  'readyToReview',
];

/** First window of the list and how much each "Show more" adds; the backend caps it at 500. */
export const CENTER_PAGE = 50;
export const CENTER_MAX = 500;

/** The state of the filter controls. The search text is what the user typed, untrimmed. */
export interface CenterFilters {
  status: CenterStatus;
  provider: ProviderFilter;
  project: string | null;
  kind: CenterKind | null;
  date: DatePreset;
  search: string;
}

export const DEFAULT_FILTERS: CenterFilters = {
  status: 'all',
  provider: 'all',
  project: null,
  kind: null,
  date: 'any',
  search: '',
};

export function startOfDay(at: number): number {
  const date = new Date(at);
  date.setHours(0, 0, 0, 0);
  return date.getTime();
}

/** The same local time `days` calendar days earlier or later (a day is not always 24 hours). */
function shiftDays(at: number, days: number): number {
  const date = new Date(at);
  date.setDate(date.getDate() + days);
  return date.getTime();
}

/** UTC milliseconds for a date preset on the local calendar: `since` inclusive, `until` exclusive. */
export function dateRange(
  preset: DatePreset,
  now: number,
): { since: number | null; until: number | null } {
  const today = startOfDay(now);
  switch (preset) {
    case 'any':
      return { since: null, until: null };
    case 'today':
      return { since: today, until: shiftDays(today, 1) };
    case 'yesterday':
      return { since: shiftDays(today, -1), until: today };
    case 'week':
      return { since: shiftDays(today, -6), until: null };
    case 'month':
      return { since: shiftDays(today, -29), until: null };
  }
}

/** The wire filter for the controls, with the date preset resolved at `now`. */
export function toInput(
  filters: CenterFilters,
  now: number,
  status: CenterStatus = filters.status,
): CenterFilterInput {
  const { since, until } = dateRange(filters.date, now);
  const search = filters.search.trim();
  return {
    status,
    provider: filters.provider,
    project: filters.project,
    kind: filters.kind,
    since,
    until,
    search: search === '' ? null : search,
  };
}

/** True when anything but the status tab narrows the list. */
export function isNarrowed(filters: CenterFilters): boolean {
  return (
    filters.provider !== 'all' ||
    filters.project !== null ||
    filters.kind !== null ||
    filters.date !== 'any' ||
    filters.search.trim() !== ''
  );
}

/** The filter that covers the whole history (what "Clear all" and "Clear read" work on). */
export function wholeHistory(status: CenterStatus): CenterFilterInput {
  return {
    status,
    provider: 'all',
    project: null,
    kind: null,
    since: null,
    until: null,
    search: null,
  };
}

export function centerKind(kind: NotificationKind): CenterKind {
  if (kind.kind === 'readyToReview') return 'readyToReview';
  return kind.attention === 'other' ? 'otherAttention' : kind.attention;
}

/** Notifications that are neither read nor dismissed: the sidebar badge. */
export function unreadTotal(counts: readonly NotificationCountView[]): number {
  return counts.reduce((sum, row) => (!row.read && !row.dismissed ? sum + row.count : sum), 0);
}

export interface DayGroup {
  /** Start of the local day, as the group's stable key. */
  day: number;
  heading: string;
  items: CenterItem[];
}

/** "Today", "Yesterday", or the date. Groups and their items keep the order given (newest first). */
export function groupByDay(i18n: I18n, items: readonly CenterItem[], now: number): DayGroup[] {
  const today = startOfDay(now);
  const yesterday = startOfDay(shiftDays(today, -1));
  const groups: DayGroup[] = [];
  const byDay = new Map<number, DayGroup>();
  for (const item of items) {
    const day = startOfDay(item.notification.createdAt);
    let group = byDay.get(day);
    if (group === undefined) {
      const heading =
        day === today
          ? i18n.t('center.today')
          : day === yesterday
            ? i18n.t('center.yesterday')
            : i18n.date(day);
      group = { day, heading, items: [] };
      byDay.set(day, group);
      groups.push(group);
    }
    group.items.push(item);
  }
  return groups;
}
