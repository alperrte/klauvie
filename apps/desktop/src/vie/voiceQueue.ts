// The rules of the voice queue (KL-016B), as pure functions: what waits, in which order, and what
// no longer deserves to be said. `announcer.ts` runs them; there is no clock and no audio here.
import type { DashboardView, PopupView } from '../api/types';
import { compareReceipts, sessionKey } from '../lib/sessions';

export interface QueuedNotice {
  readonly notice: PopupView;
  /** When it arrived (ms). */
  readonly at: number;
}

/** At most this many notices wait. Twenty at once never talk for minutes. */
export const QUEUE_LIMIT = 4;
/** A notice that has waited longer than this is old news and is dropped. */
export const WAIT_LIMIT_MS = 20_000;
/** From this used share (hundredths of a percent) a warning is the 90 % one, below it the 75 % one. */
export const HIGH_USAGE = 9_000;

/**
 * Lower speaks first. Every P1 notification comes before every P2 one, as in the popup contract
 * (`klauvie-app/src/popup.rs`); this only orders the P2 kinds among themselves.
 */
export function rank({ kind, limit }: PopupView): number {
  switch (kind) {
    case 'question':
    case 'permission':
    case 'otherAttention':
      return 0;
    case 'limitReached':
      return 1;
    case 'limitWarning':
      return limit && limit.used >= HIGH_USAGE ? 2 : 4;
    case 'readyToReview':
      return 3;
    case 'limitRenewed':
      return 5;
  }
}

/**
 * Notices with the same topic replace each other while they wait: a higher limit step makes the
 * lower one pointless, and "ready to review" twice in a row says nothing new. A session that needs
 * the user is always its own topic.
 */
function topic({ id, kind, provider, limit }: PopupView): string {
  if (limit) return `limit:${provider}:${limit.account ?? ''}:${limit.periodMinutes}`;
  return kind === 'readyToReview' ? `review:${provider}` : id;
}

/** Adds a notice in speaking order. Over the limit, the least important, newest one gives way. */
export function enqueue(
  queue: readonly QueuedNotice[],
  notice: PopupView,
  at: number,
): QueuedNotice[] {
  if (queue.some((waiting) => waiting.notice.id === notice.id)) return [...queue];
  const subject = topic(notice);
  return [...queue.filter((waiting) => topic(waiting.notice) !== subject), { notice, at }]
    .sort((a, b) => rank(a.notice) - rank(b.notice) || a.at - b.at)
    .slice(0, QUEUE_LIMIT);
}

export function isStale(queued: QueuedNotice, now: number): boolean {
  return now - queued.at > WAIT_LIMIT_MS;
}

/**
 * False when the dashboard shows that a notice lost its reason: it was read or dismissed, its
 * session no longer needs the user, or the session has a newer notification. The dashboard lists
 * only what can still be a note on the desk, so a notice missing from a view that was requested
 * after it arrived is over too, unless the view's provider filter hides it.
 */
export function stillCurrent(
  { notice, at }: QueuedNotice,
  view: DashboardView,
  requestedAt: number,
): boolean {
  if (notice.limit) return true;
  const item = view.notifications.find(({ receipt }) => receipt === notice.id);
  if (!item) {
    const filtered = view.provider !== 'all' && view.provider !== notice.provider;
    return filtered || requestedAt <= at;
  }
  if (item.readAt !== null || item.dismissedAt !== null) return false;
  const key = sessionKey(item);
  const superseded = view.notifications.some(
    (other) => sessionKey(other) === key && compareReceipts(other.receipt, item.receipt) > 0,
  );
  if (superseded) return false;
  if (item.priority !== 'p1') return true;
  const session = Object.values(view.sections)
    .flatMap((section) => section.sessions)
    .find((candidate) => sessionKey(candidate) === key);
  return session === undefined || session.state.kind === 'needsAttention';
}
