// Domain → UI mapping for sessions, sections and Vie's notes (DASHBOARD §4–§6, §21).
import {
  Activity,
  CircleDashed,
  Eye,
  History,
  Hourglass,
  Layers,
  type LucideIcon,
} from 'lucide-react';

import type { I18n } from '../i18n';
import type {
  AgentKind,
  DashboardView,
  NotificationItem,
  NotificationKind,
  ProviderId,
  SectionKind,
  SessionCountView,
  SessionRef,
  SessionView,
} from '../api/types';
import type { SegmentAccent } from '../components/ui/SegmentedNav';
import { statusLabel, type StatusKind } from './status';
import { absolute, clock, duration, relative } from './time';

export const SECTION_ORDER: readonly SectionKind[] = [
  'waiting',
  'review',
  'activity',
  'lastKnown',
  'other',
];

/** Icon and accent of a section; its words are catalog keys (`section.<kind>.heading|label|short`). */
export interface SectionMeta {
  icon: LucideIcon;
  accent: SegmentAccent;
}

export const SECTION_META: Record<SectionKind, SectionMeta> = {
  waiting: { icon: Hourglass, accent: 'warning' },
  review: { icon: Eye, accent: 'review' },
  activity: { icon: Activity, accent: 'active' },
  lastKnown: { icon: History, accent: 'secondary' },
  other: { icon: CircleDashed, accent: 'secondary' },
};

export const ALL_ICON = Layers;

/** Words of a section: its list heading, its segment label and the short label below 790 px. */
export function sectionText(i18n: I18n, kind: SectionKind) {
  const { t } = i18n;
  return {
    heading: t(`section.${kind}.heading`),
    label: t(`section.${kind}.label`),
    shortLabel: t(`section.${kind}.short`),
    description: kind === 'lastKnown' ? t('section.lastKnown.description') : undefined,
  };
}

/** Status shown for a session. An ended session is "Session ended", whatever its state. */
export function sessionStatus(session: SessionView): StatusKind {
  if (session.lifecycle === 'ended') return 'ended';
  switch (session.state.kind) {
    case 'needsAttention':
      return session.state.attention === 'other' ? 'attention' : session.state.attention;
    case 'readyToReview':
      return 'review';
    case 'activityObserved':
      // The main turn paused while the provider still reports subagents in flight: not finished.
      return session.agents.length > 0 ? 'agents' : 'activity';
    case 'unknown':
      return 'unknown';
  }
}

/** A `LastKnown` session speaks in the past tense (DASHBOARD §5). */
export function lastKnownLabel(i18n: I18n, session: SessionView): string | undefined {
  if (session.freshness !== 'lastKnown') return undefined;
  const kind = sessionStatus(session);
  switch (kind) {
    case 'permission':
    case 'question':
    case 'attention':
    case 'review':
    case 'agents':
    case 'activity':
      return i18n.t(`lastKnown.${kind}`);
    default:
      return undefined;
  }
}

/** The status line of a card or the drawer: past tense for a previous run, a count for agents. */
export function sessionLabel(i18n: I18n, session: SessionView): string {
  const kind = sessionStatus(session);
  const past = lastKnownLabel(i18n, session);
  if (past) return past;
  if (kind === 'agents') return i18n.t('agents.count', { count: session.agents.length });
  return statusLabel(i18n, kind, activityLabel(i18n, session));
}

/** What to call a running agent: the provider's name as received, else its kind. */
export function agentName(i18n: I18n, agent: { kind: AgentKind; name: string | null }): string {
  return agent.name ?? i18n.t(`agents.kind.${agent.kind}`);
}

export function activityLabel(i18n: I18n, session: SessionView): string | undefined {
  const category = session.lastActivity?.category;
  return category ? i18n.t(`activity.${category}`) : undefined;
}

/** One-sentence explanation in the drawer (DASHBOARD §4). */
export function statusSentence(i18n: I18n, session: SessionView): string {
  const kind = sessionStatus(session);
  const category = session.lastActivity?.category;
  if (kind === 'activity' && category) {
    const activity = i18n.t(`activityInline.${category}`);
    return i18n.t('sentence.activityKnown', { activity });
  }
  return i18n.t(`sentence.${kind}`);
}

export interface TimeLabel {
  text: string;
  title: string;
}

/** The card's single time value (DASHBOARD §6.4). */
export function cardTime(i18n: I18n, session: SessionView, now: number): TimeLabel {
  const kind = sessionStatus(session);
  const at = (value: number, text: string): TimeLabel => ({ text, title: absolute(i18n, value) });
  if (session.freshness === 'lastKnown') {
    return at(session.lastSeenAt, relative(i18n, session.lastSeenAt, now));
  }
  switch (kind) {
    case 'permission':
    case 'question':
    case 'attention': {
      const since = session.stateChangedAt ?? session.lastSeenAt;
      return {
        text: duration(i18n, since, now),
        title: i18n.t('time.inState', { start: absolute(i18n, since) }),
      };
    }
    case 'review':
    case 'ended': {
      const since = session.stateChangedAt ?? session.lastSeenAt;
      return at(since, relative(i18n, since, now));
    }
    case 'agents':
    case 'activity': {
      const seen = session.lastActivity?.at ?? session.lastSeenAt;
      return at(seen, relative(i18n, seen, now));
    }
    case 'unknown':
      return at(
        session.lastSeenAt,
        i18n.t('time.lastEventAgo', { when: relative(i18n, session.lastSeenAt, now) }),
      );
  }
}

/** "14:16" today, a full date otherwise. */
export function whenLabel(i18n: I18n, at: number, now: number): string {
  return new Date(at).toDateString() === new Date(now).toDateString()
    ? clock(i18n, at)
    : absolute(i18n, at);
}

/** Drawer time line: "12 dk · başlangıç 14:16" for waiting, "Başlangıç 14:16" otherwise. */
export function drawerTime(i18n: I18n, session: SessionView, now: number): string {
  if (session.stateChangedAt === null) {
    return i18n.t('drawer.time.lastEvent', { when: whenLabel(i18n, session.lastSeenAt, now) });
  }
  const start = whenLabel(i18n, session.stateChangedAt, now);
  const waiting = session.state.kind === 'needsAttention' && session.lifecycle === 'observed';
  if (waiting && session.freshness === 'liveVerified') {
    return i18n.t('drawer.time.waiting', {
      duration: duration(i18n, session.stateChangedAt, now),
      start,
    });
  }
  return i18n.t('drawer.time.since', { start });
}

/** Raw domain state for the technical details: "NeedsAttention(Permission) · Observed · LiveVerified". */
export function domainState(session: SessionView): string {
  const state =
    session.state.kind === 'needsAttention'
      ? `NeedsAttention(${capitalize(session.state.attention)})`
      : capitalize(session.state.kind);
  return `${state} · ${capitalize(session.lifecycle)} · ${capitalize(session.freshness)}`;
}

function capitalize(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

export function sessionKey(session: SessionRef): string {
  return `${session.provider}:${session.sessionId}`;
}

export function refOf(session: SessionRef): SessionRef {
  return { provider: session.provider, sessionId: session.sessionId };
}

/** "· oturum a3f9" is added only when project and provider are the same (DASHBOARD §6.3). */
export function needsShortId(sessions: readonly SessionView[]): Set<string> {
  const groups = new Map<string, number>();
  const groupOf = (session: SessionView) => `${session.provider}|${session.projectName ?? ''}`;
  for (const session of sessions) {
    groups.set(groupOf(session), (groups.get(groupOf(session)) ?? 0) + 1);
  }
  return new Set(
    sessions
      .filter((session) => (groups.get(groupOf(session)) ?? 0) > 1)
      .map((session) => sessionKey(session)),
  );
}

export function shortId(sessionId: string): string {
  return sessionId.slice(0, 4);
}

// Counts

export function sectionTotal(view: DashboardView): number {
  return SECTION_ORDER.reduce((sum, kind) => sum + view.sections[kind].total, 0);
}

/** Sessions per provider, from the counts that always cover every provider. */
export function providerTotals(
  counts: readonly SessionCountView[],
): Record<'all' | ProviderId, number> {
  const totals = { all: 0, claude: 0, codex: 0 };
  for (const row of counts) {
    totals[row.provider] += row.count;
    totals.all += row.count;
  }
  return totals;
}

/** Live waiting sessions of every provider, for the sidebar badge. */
export function waitingTotal(counts: readonly SessionCountView[]): number {
  return counts
    .filter(
      (row) =>
        row.state.kind === 'needsAttention' &&
        row.lifecycle === 'observed' &&
        row.freshness === 'liveVerified',
    )
    .reduce((sum, row) => sum + row.count, 0);
}

// Notifications and Vie's notes

export function isUnread(item: NotificationItem): boolean {
  return item.readAt === null && item.dismissedAt === null;
}

export function notificationStatus(kind: NotificationKind): StatusKind {
  if (kind.kind === 'readyToReview') return 'review';
  return kind.attention === 'other' ? 'attention' : kind.attention;
}

/** Kind label in the drawer (DASHBOARD §12). */
export function kindLabel(i18n: I18n, kind: StatusKind): string {
  return i18n.t(`kind.${kind}`);
}

/**
 * Vie's sentence on a note (VIE_CHARACTER §5.1, balanced voice). It is voice only: every fact is
 * also on the note's status line. No durations, no "done", no urgency.
 */
export function noteSays(i18n: I18n, kind: StatusKind): string | undefined {
  switch (kind) {
    case 'permission':
    case 'question':
    case 'attention':
    case 'review':
      return i18n.t(`vie.says.${kind}`);
    default:
      return undefined;
  }
}

/**
 * Status text of a note. A note of a session from the previous run speaks in the past tense
 * ("Before the restart: was waiting for permission"), so it never claims a current wait.
 */
export function noteStatusText(
  i18n: I18n,
  kind: StatusKind,
  session: Pick<SessionView, 'freshness'> | undefined,
): string {
  if (session?.freshness === 'lastKnown') {
    switch (kind) {
      case 'permission':
      case 'question':
      case 'attention':
      case 'review':
        return i18n.t(`lastKnown.${kind}`);
      default:
        break;
    }
  }
  return statusLabel(i18n, kind);
}

export const DESK_LIMIT = 3;

function compareReceipts(a: string, b: string): number {
  const left = BigInt(a);
  const right = BigInt(b);
  return left < right ? -1 : left > right ? 1 : 0;
}

/** Newest first; equal times fall back to the receipt so the order is stable. */
function newestFirst(a: NotificationItem, b: NotificationItem): number {
  return b.createdAt - a.createdAt || compareReceipts(b.receipt, a.receipt);
}

/** P1 before P2; within a priority the newest. */
function moreImportant(a: NotificationItem, b: NotificationItem): number {
  if (a.priority !== b.priority) return a.priority === 'p1' ? -1 : 1;
  return newestFirst(a, b);
}

/** Desk group: current P1 (still waiting), current P2, then notes of the previous run. */
function deskGroup(item: NotificationItem, session: SessionView | undefined): number {
  if (session?.freshness === 'lastKnown') return 2;
  return item.priority === 'p1' ? 0 : 1;
}

export interface Desk {
  notes: NotificationItem[];
  /** Notes beyond the desk limit. */
  rest: number;
  /** More notifications exist than the dashboard listed, so `rest` is a lower bound. */
  restIsLowerBound: boolean;
}

/**
 * Whether a notification still describes what the session is doing. An attention notification
 * (question, permission) whose session has since moved on (a Stop of the same turn, a new state)
 * is history: it stays in the notification list, but no longer claims the agent is waiting. When
 * the session is not known the note is kept, because nothing proves it was resolved.
 */
export function isStillWaiting(item: NotificationItem, session: SessionView | undefined): boolean {
  if (item.kind.kind !== 'needsAttention') return true;
  return session === undefined || session.state.kind === 'needsAttention';
}

/**
 * Each session's most important unread notification, keyed by `sessionKey`. With `sessions`, an
 * unread attention note whose session no longer needs attention is skipped (never read or
 * dismissed), so a newer note of the same session can take its place.
 */
export function bestUnread(
  notifications: readonly NotificationItem[],
  sessions?: ReadonlyMap<string, SessionView>,
): Map<string, NotificationItem> {
  const best = new Map<string, NotificationItem>();
  for (const item of notifications) {
    if (!isUnread(item)) continue;
    if (sessions && !isStillWaiting(item, sessions.get(sessionKey(item)))) continue;
    const key = sessionKey(item);
    const current = best.get(key);
    if (!current || moreImportant(item, current) < 0) best.set(key, item);
  }
  return best;
}

export function deskNotes(
  notifications: readonly NotificationItem[],
  more = false,
  sessions?: ReadonlyMap<string, SessionView>,
): Desk {
  // Each group is newest first, so an old note never sits in front of a current one.
  const group = (item: NotificationItem) => deskGroup(item, sessions?.get(sessionKey(item)));
  const ordered = [...bestUnread(notifications, sessions).values()].sort(
    (a, b) => group(a) - group(b) || newestFirst(a, b),
  );
  return {
    notes: ordered.slice(0, DESK_LIMIT),
    rest: Math.max(0, ordered.length - DESK_LIMIT),
    restIsLowerBound: more,
  };
}

/** Every session shown in the dashboard, keyed for note lookups. */
export function sessionIndex(view: DashboardView): Map<string, SessionView> {
  const index = new Map<string, SessionView>();
  for (const kind of SECTION_ORDER) {
    for (const session of view.sections[kind].sessions) index.set(sessionKey(session), session);
  }
  return index;
}

export function projectTitle(
  i18n: I18n,
  session: Pick<SessionView, 'projectName'> | undefined,
): string {
  return session?.projectName ?? i18n.t('project.unknown');
}

/** Orders two 64-bit decimal strings. */
export function compareRevisions(a: string, b: string): number {
  return compareReceipts(a, b);
}
