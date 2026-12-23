import { describe, expect, it } from 'vitest';

import { i18nFor } from '../../i18n';
import type { NotificationCountView } from '../../api/types';
import { dashboard, health, session } from '../../test/factories';
import { chipFor, isStartupFailure, stripItems } from './health';

const { t } = i18nFor('tr');

function countRow(read: boolean, dismissed: boolean, count: number): NotificationCountView {
  return {
    provider: 'claude',
    kind: { kind: 'needsAttention', attention: 'question' },
    priority: 'p1',
    read,
    dismissed,
    count,
  };
}
const unread = (count: number) => [countRow(false, false, count)];

describe('chipFor', () => {
  it('never shows a success tone while monitoring', () => {
    expect(chipFor(t, health())).toEqual({ label: 'İzleniyor', tone: 'active' });
  });

  it('follows the §9.1 priority order', () => {
    expect(chipFor(t, health({ phase: 'starting' })).label).toBe('Başlatılıyor…');
    expect(chipFor(t, health({ startupFailed: true })).label).toBe('İzlenmiyor');
    expect(
      chipFor(t, health({ storage: 'manualRetryRequired', ipc: { kind: 'unavailable' } })).label,
    ).toBe('Kayıt durdu');
    expect(chipFor(t, health({ ipc: { kind: 'unavailable' } })).label).toBe('Olay alınamıyor');
    expect(chipFor(t, health({ ipc: { kind: 'retrying', attempt: 2, delayMs: 1000 } })).tone).toBe(
      'warning',
    );
    expect(chipFor(t, health({ storage: 'busy' })).label).toBe('Gecikmeli');
    expect(chipFor(t, health({ phase: 'degraded' })).label).toBe('Kısıtlı izleme');
  });
});

describe('isStartupFailure', () => {
  it('takes the whole page only when there is nothing to show', () => {
    const failed = health({ startupFailed: true });
    expect(isStartupFailure(dashboard({ health: failed }))).toBe(true);
    expect(isStartupFailure(dashboard({ health: failed, sections: { review: [session()] } }))).toBe(
      false,
    );
  });
});

describe('stripItems', () => {
  it('is empty for a healthy runtime', () => {
    expect(stripItems(t, dashboard())).toEqual([]);
  });

  it('orders errors before warnings and the pending summary last', () => {
    const view = dashboard({
      health: health({ trustLoadFailed: true, storage: 'manualRetryRequired' }),
      pendingSummary: { count: 3 },
      notificationCounts: unread(3),
    });
    expect(stripItems(t, view).map((item) => item.id)).toEqual(['storage', 'trust', 'pending']);
    expect(stripItems(t, view).at(-1)?.title).toBe('3 bekleyen bildirimin var.');
  });

  it('hides the pending summary once acknowledged', () => {
    const view = dashboard({ pendingSummary: { count: 2 }, notificationCounts: unread(2) });
    expect(stripItems(t, view, true)).toEqual([]);
  });

  // KL-014G.1 §11: the startup summary counted read notifications too (20 on the line, 19 on
  // the bell) and never followed new ones. The line now shows the bell's number.
  it('counts the pending line like the bell: unread and not dismissed, from the same view', () => {
    const view = dashboard({
      pendingSummary: { count: 20 },
      notificationCounts: [
        countRow(false, false, 19),
        countRow(true, false, 1),
        countRow(false, true, 4),
        countRow(true, true, 2),
      ],
    });
    expect(stripItems(t, view).at(-1)?.title).toBe('19 bekleyen bildirimin var.');
  });

  it('hides the pending line when nothing is unread any more', () => {
    const view = dashboard({
      pendingSummary: { count: 3 },
      notificationCounts: [countRow(true, false, 3)],
    });
    expect(stripItems(t, view)).toEqual([]);
  });

  it('keeps the startup error in the strip when sessions are still shown', () => {
    const view = dashboard({
      health: health({ startupFailed: true }),
      sections: { lastKnown: [session({ freshness: 'lastKnown' })] },
    });
    expect(stripItems(t, view)[0]).toMatchObject({ id: 'startup', actions: ['retry'] });
  });
});
