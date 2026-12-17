import { describe, expect, it } from 'vitest';

import type { CenterItem } from '../api/types';
import { i18nFor } from '../i18n';
import { NOW, notification } from '../test/factories';
import {
  DEFAULT_FILTERS,
  centerKind,
  groupByDay,
  isNarrowed,
  startOfDay,
  tabCount,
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

describe('toInput', () => {
  it('starts on the New tab with no search', () => {
    expect(DEFAULT_FILTERS).toEqual({ status: 'unread', search: '' });
  });

  it('trims the search and sends an empty one as null', () => {
    expect(toInput({ ...DEFAULT_FILTERS, search: '  klauvie ' }).search).toBe('klauvie');
    expect(toInput({ ...DEFAULT_FILTERS, search: '   ' }).search).toBeNull();
  });

  it('sends only the tab and the search, never a provider, project, kind or date', () => {
    expect(toInput({ status: 'earlier', search: 'ödeme' })).toEqual({
      status: 'earlier',
      provider: 'all',
      project: null,
      kind: null,
      since: null,
      until: null,
      search: 'ödeme',
    });
  });
});

describe('isNarrowed, wholeHistory and tabCount', () => {
  it('is narrowed only by a search, never by the tab', () => {
    expect(isNarrowed({ status: 'earlier', search: '' })).toBe(false);
    expect(isNarrowed({ ...DEFAULT_FILTERS, search: ' x' })).toBe(true);
    expect(isNarrowed({ ...DEFAULT_FILTERS, search: '  ' })).toBe(false);
  });

  it('ignores the search for a whole-tab change', () => {
    expect(wholeHistory('earlier')).toEqual({
      status: 'earlier',
      provider: 'all',
      project: null,
      kind: null,
      since: null,
      until: null,
      search: null,
    });
  });

  it('counts read and dismissed notifications together under Earlier', () => {
    const counts = { unread: 2, read: 3, dismissed: 4 };
    expect(tabCount(counts, 'unread')).toBe(2);
    expect(tabCount(counts, 'earlier')).toBe(7);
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
