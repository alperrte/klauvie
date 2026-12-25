import { describe, expect, it } from 'vitest';

import type { LimitKind, PopupView } from '../api/types';
import { dashboard, notification, session } from '../test/factories';
import { enqueue, isStale, QUEUE_LIMIT, stillCurrent, WAIT_LIMIT_MS } from './voiceQueue';
import type { QueuedNotice } from './voiceQueue';

const notice = (id: string, kind: PopupView['kind'], more: Partial<PopupView> = {}): PopupView => ({
  id,
  priority: kind === 'question' || kind === 'permission' ? 'p1' : 'p2',
  kind,
  provider: 'claude',
  project: null,
  limit: null,
  more: 0,
  ...more,
});

const limit = (
  id: number,
  kind: LimitKind,
  used: number,
  more: { provider?: 'claude' | 'codex'; account?: number | null; periodMinutes?: number } = {},
): PopupView => {
  const { provider = 'claude', account = null, periodMinutes = 300 } = more;
  return notice(`limit-${id}`, kind, {
    provider,
    limit: { kind, provider, account, periodMinutes, used, resetsAt: null },
  });
};

const fill = (...notices: PopupView[]): QueuedNotice[] =>
  notices.reduce<QueuedNotice[]>((queue, next, at) => enqueue(queue, next, at), []);
const ids = (queue: QueuedNotice[]) => queue.map((queued) => queued.notice.id);

describe('voice queue order', () => {
  it('puts what needs the user first, then the limits by weight around a review', () => {
    const other = { provider: 'codex' } as const;
    expect(ids(fill(notice('1', 'readyToReview'), notice('2', 'question')))).toEqual(['2', '1']);
    expect(
      ids(
        fill(
          limit(1, 'limitRenewed', 0),
          limit(2, 'limitWarning', 7_600, other),
          notice('3', 'readyToReview'),
          limit(4, 'limitWarning', 9_000, { periodMinutes: 10_080 }),
        ),
      ),
    ).toEqual(['limit-4', '3', 'limit-2', 'limit-1']);
    expect(
      ids(fill(limit(4, 'limitWarning', 9_500, other), limit(5, 'limitReached', 10_000))),
    ).toEqual(['limit-5', 'limit-4']);
  });

  it('keeps the order of arrival among equals', () => {
    expect(ids(fill(notice('1', 'question'), notice('2', 'permission')))).toEqual(['1', '2']);
  });

  it('holds a few of twenty notices and lets the least important go', () => {
    const reviews = Array.from({ length: 10 }, (_, i) =>
      limit(i, 'limitWarning', 7_600, { account: i }),
    );
    const asks = Array.from({ length: 10 }, (_, i) => notice(String(i), 'question'));
    const queue = fill(...reviews, ...asks);
    expect(queue).toHaveLength(QUEUE_LIMIT);
    expect(ids(queue)).toEqual(['0', '1', '2', '3']);
  });

  it('holds the same notice once', () => {
    expect(ids(fill(notice('1', 'question'), notice('1', 'question')))).toEqual(['1']);
  });
});

describe('what replaces what', () => {
  it('a higher step replaces the lower one of the same limit only', () => {
    const queue = fill(
      limit(1, 'limitWarning', 7_600),
      limit(2, 'limitWarning', 7_600, { periodMinutes: 10_080 }),
      limit(3, 'limitWarning', 7_600, { provider: 'codex' }),
      limit(4, 'limitReached', 10_000),
    );
    expect(ids(queue)).toEqual(['limit-4', 'limit-2', 'limit-3']);
  });

  it('keeps two accounts apart', () => {
    const queue = fill(
      limit(1, 'limitReached', 10_000, { account: 1 }),
      limit(2, 'limitReached', 10_000, { account: 2 }),
    );
    expect(ids(queue)).toEqual(['limit-1', 'limit-2']);
  });

  it('says "ready to review" once per provider, but never merges two questions', () => {
    const codex = { provider: 'codex' } as const;
    expect(
      ids(
        fill(
          notice('1', 'readyToReview'),
          notice('2', 'readyToReview', codex),
          notice('3', 'readyToReview'),
        ),
      ),
    ).toEqual(['2', '3']);
    expect(fill(notice('4', 'question'), notice('5', 'question'))).toHaveLength(2);
  });
});

describe('what is no longer worth saying', () => {
  it('goes stale after the wait limit', () => {
    const queued = { notice: notice('1', 'question'), at: 1_000 };
    expect(isStale(queued, 1_000 + WAIT_LIMIT_MS)).toBe(false);
    expect(isStale(queued, 1_001 + WAIT_LIMIT_MS)).toBe(true);
  });

  const ask = notification({ receipt: '9', sessionId: 's', readAt: null });
  const waiting = session({ sessionId: 's' });

  const ARRIVED = 1_000;
  const LATER = ARRIVED + 1;
  const queued = (it: PopupView): QueuedNotice => ({ notice: it, at: ARRIVED });

  it('stays while its session still waits', () => {
    const of = (it: PopupView, view: ReturnType<typeof dashboard>) =>
      stillCurrent(queued(it), view, LATER);
    const view = dashboard({ notifications: [ask], sections: { waiting: [waiting] } });
    expect(of(notice('9', 'permission'), view)).toBe(true);
    expect(of(notice('9', 'permission'), dashboard({ notifications: [ask] }))).toBe(true);
    expect(of(limit(9, 'limitReached', 10_000), view)).toBe(true);
  });

  it('ends when the dashboard stops listing it, not when it could not list it yet', () => {
    const question = queued(notice('9', 'question'));
    expect(stillCurrent(question, dashboard(), LATER)).toBe(false);
    expect(stillCurrent(question, dashboard(), ARRIVED)).toBe(true);
    expect(stillCurrent(question, dashboard({ provider: 'claude' }), LATER)).toBe(false);
    expect(stillCurrent(question, dashboard({ provider: 'codex' }), LATER)).toBe(true);
  });

  it('ends when it is read or dismissed, answered, or followed by a newer one', () => {
    const of = (view: ReturnType<typeof dashboard>) =>
      stillCurrent(queued(notice('9', 'permission')), view, LATER);
    const sections = { waiting: [waiting] };
    expect(of(dashboard({ notifications: [{ ...ask, readAt: 1 }], sections }))).toBe(false);
    expect(of(dashboard({ notifications: [{ ...ask, dismissedAt: 1 }], sections }))).toBe(false);
    const newer = notification({ receipt: '10', sessionId: 's' });
    expect(of(dashboard({ notifications: [newer, ask], sections }))).toBe(false);
    const working = session({ sessionId: 's', state: { kind: 'activityObserved' } });
    expect(of(dashboard({ notifications: [ask], sections: { activity: [working] } }))).toBe(false);
  });

  it('ends when the session whose reply was ready works again', () => {
    const ready = { kind: { kind: 'readyToReview' }, priority: 'p2' } as const;
    const review = notification({ ...ready, receipt: '9', sessionId: 's' });
    const of = (sections: Parameters<typeof dashboard>[0]) =>
      stillCurrent(
        queued(notice('9', 'readyToReview')),
        dashboard({ notifications: [review], ...sections }),
        LATER,
      );
    const finished = session({ sessionId: 's', state: { kind: 'readyToReview' } });
    const working = session({ sessionId: 's', state: { kind: 'activityObserved' } });
    expect(of({ sections: { review: [finished] } })).toBe(true);
    expect(of({ sections: { activity: [working] } })).toBe(false);
    expect(of({ sections: { other: [{ ...working, lifecycle: 'ended' }] } })).toBe(true);
  });
});
