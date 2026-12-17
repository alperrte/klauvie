// Notification centre helpers (KL-011, KL-014G.2): the two tabs, the search, day groups and the
// sidebar badge. Pure functions: no I/O, and the clock is always passed in.
import type {
  CenterCounts,
  CenterFilterInput,
  CenterItem,
  CenterKind,
  NotificationCountView,
  NotificationKind,
} from '../api/types';
import type { I18n } from '../i18n';

/** "New" shows unread notifications; "Earlier" shows read or dismissed ones. */
export type CenterTab = 'unread' | 'earlier';

export const CENTER_TABS: readonly CenterTab[] = ['unread', 'earlier'];

/** First window of the list and how much each "Show more" adds; the backend caps it at 500. */
export const CENTER_PAGE = 50;
export const CENTER_MAX = 500;

/** The state of the centre's controls. The search text is what the user typed, untrimmed. */
export interface CenterFilters {
  status: CenterTab;
  search: string;
}

export const DEFAULT_FILTERS: CenterFilters = { status: 'unread', search: '' };

/** How many notifications each tab holds, from the counts of one read. */
export function tabCount(counts: CenterCounts, tab: CenterTab): number {
  return tab === 'unread' ? counts.unread : counts.read + counts.dismissed;
}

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

/** The filter that covers every notification of a tab, whatever was searched. */
export function wholeHistory(status: CenterTab): CenterFilterInput {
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

/** The wire filter for the controls: the tab and the trimmed search, nothing else. */
export function toInput(filters: CenterFilters): CenterFilterInput {
  const search = filters.search.trim();
  return { ...wholeHistory(filters.status), search: search === '' ? null : search };
}

/** True when the search narrows the list. */
export function isNarrowed(filters: CenterFilters): boolean {
  return filters.search.trim() !== '';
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
