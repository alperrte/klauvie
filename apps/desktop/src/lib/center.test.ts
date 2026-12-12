import { describe, expect, it } from 'vitest';

import type { CenterItem } from '../api/types';
import { i18nFor } from '../i18n';
import { NOW, notification } from '../test/factories';
import {
  DEFAULT_FILTERS,
  centerKind,
  dateRange,
  groupByDay,
  isNarrowed,
  startOfDay,
  toInput,
  unreadTotal,
  wholeHistory,
} from './center';

const DAY_MS = 24 * 60 * 60 * 1000;
const en = i18nFor('en');
const today = startOfDay(NOW);

function item(createdAt: number): CenterItem {
  return { notification: notification({ createdAt }), projectName: 'klauvie' };
}

describe('dateRange', () => {
  it('has no bounds for "any time"', () => {
    expect(dateRange('any', NOW)).toEqual({ since: null, until: null });
  });

  it('covers exactly the local day for today and yesterday, end exclusive', () => {
    const t = dateRange('today', NOW);
    expect(t.since).toBe(today);
    expect(t.until).toBe(new Date(2026, 11, 11).getTime());
    const y = dateRange('yesterday', NOW);
    expect(y.since).toBe(new Date(2026, 11, 9).getTime());
    expect(y.until).toBe(today);
  });

  it('reaches back 7 and 30 calendar days including today, with no end', () => {
    expect(dateRange('week', NOW)).toEqual({ since: new Date(2026, 11, 4).getTime(), until: null });
    expect(dateRange('month', NOW)).toEqual({
      since: new Date(2026, 10, 11).getTime(),
      until: null,
    });
  });
});

describe('toInput', () => {
  it('trims the search and sends an empty one as null', () => {
    expect(toInput({ ...DEFAULT_FILTERS, search: '  klauvie ' }, NOW).search).toBe('klauvie');
    expect(toInput({ ...DEFAULT_FILTERS, search: '   ' }, NOW).search).toBeNull();
  });

  it('resolves the date preset and lets a status override the tab', () => {
    const input = toInput({ ...DEFAULT_FILTERS, status: 'read', date: 'today' }, NOW, 'unread');
    expect(input.status).toBe('unread');
    expect(input.since).toBe(today);
    expect(input.until).toBe(today + DAY_MS);
  });
});

describe('isNarrowed and wholeHistory', () => {
  it('ignores the status tab but counts every other control', () => {
    expect(isNarrowed({ ...DEFAULT_FILTERS, status: 'unread' })).toBe(false);
    expect(isNarrowed({ ...DEFAULT_FILTERS, provider: 'codex' })).toBe(true);
    expect(isNarrowed({ ...DEFAULT_FILTERS, project: 'klauvie' })).toBe(true);
    expect(isNarrowed({ ...DEFAULT_FILTERS, kind: 'question' })).toBe(true);
    expect(isNarrowed({ ...DEFAULT_FILTERS, date: 'week' })).toBe(true);
    expect(isNarrowed({ ...DEFAULT_FILTERS, search: ' x' })).toBe(true);
    expect(isNarrowed({ ...DEFAULT_FILTERS, search: '  ' })).toBe(false);
  });

  it('ignores every filter for a whole-history change', () => {
    expect(wholeHistory('read')).toEqual({
      status: 'read',
      provider: 'all',
      project: null,
      kind: null,
      since: null,
      until: null,
      search: null,
    });
  });
});

describe('centerKind', () => {
  it('maps notification kinds to the filter kinds', () => {
    expect(centerKind({ kind: 'readyToReview' })).toBe('readyToReview');
    expect(centerKind({ kind: 'needsAttention', attention: 'other' })).toBe('otherAttention');
    expect(centerKind({ kind: 'needsAttention', attention: 'question' })).toBe('question');
    expect(centerKind({ kind: 'needsAttention', attention: 'permission' })).toBe('permission');
  });
});

describe('unreadTotal', () => {
  it('counts only notifications that are neither read nor dismissed, for every provider', () => {
    expect(
      unreadTotal([
        {
          provider: 'claude',
          kind: { kind: 'readyToReview' as const },
          priority: 'p2' as const,
          read: false,
          dismissed: false,
          count: 2,
        },
        {
          provider: 'codex',
          kind: { kind: 'readyToReview' as const },
          priority: 'p2' as const,
          read: false,
          dismissed: false,
          count: 1,
        },
        {
          provider: 'claude',
          kind: { kind: 'readyToReview' as const },
          priority: 'p2' as const,
          read: true,
          dismissed: false,
          count: 5,
        },
        {
          provider: 'claude',
          kind: { kind: 'readyToReview' as const },
          priority: 'p2' as const,
          read: false,
          dismissed: true,
          count: 4,
        },
        {
          provider: 'codex',
          kind: { kind: 'readyToReview' as const },
          priority: 'p2' as const,
          read: true,
          dismissed: true,
          count: 3,
        },
      ]),
    ).toBe(3);
    expect(unreadTotal([])).toBe(0);
  });
});

describe('groupByDay', () => {
  it('groups by local day, keeps the order and names today and yesterday', () => {
    const items = [
      item(NOW - 60_000),
      item(today + 1000),
      item(today - 60_000),
      item(today - DAY_MS - 5000),
      item(new Date(2026, 11, 1, 9, 0).getTime()),
    ];
    const groups = groupByDay(en, items, NOW);
    expect(groups.map((g) => g.heading)).toEqual([
      'Today',
      'Yesterday',
      'December 8, 2026',
      'December 1, 2026',
    ]);
    expect(groups.map((g) => g.items.length)).toEqual([2, 1, 1, 1]);
    expect(groups[0]?.items[0]).toBe(items[0]);
  });

  it('writes older dates in the selected language', () => {
    const groups = groupByDay(i18nFor('tr'), [item(new Date(2026, 11, 1, 9, 0).getTime())], NOW);
    expect(groups[0]?.heading).toBe('1 Aralık 2026');
  });

  it('is empty for no notifications', () => {
    expect(groupByDay(en, [], NOW)).toEqual([]);
  });
});
