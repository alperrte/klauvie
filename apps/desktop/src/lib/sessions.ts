// Domain → UI mapping for sessions, project groups and Vie's notes (DASHBOARD §4–§6, §21).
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
import { statusLabel, type StatusKind } from './status';
import { absolute, clock, duration, relative } from './time';

export const SECTION_ORDER: readonly SectionKind[] = [
  'waiting',
  'review',
  'activity',
  'lastKnown',
  'other',
];

/**
 * After this long without any event, a session seen at work no longer looks at work. In 17,000
 * recorded gaps inside running Claude and Codex turns none reached 30 minutes, so a longer silence
 * most likely means a lost Stop or SubagentStop, or a closed terminal.
 */
export const QUIET_AFTER_MS = 30 * 60_000;

/**
 * Status shown for a session. An ended session is "Session ended", whatever its state. A silent
 * one is "No recent signal": that is what Klauvie knows, not that the work finished. It is derived
 * for display only, so nothing is stored or notified and the next event brings the status back.
 */
export function sessionStatus(session: SessionView, now: number): StatusKind {
  if (session.lifecycle === 'ended') return 'ended';
  switch (session.state.kind) {
    case 'needsAttention':
      return session.state.attention === 'other' ? 'attention' : session.state.attention;
    case 'readyToReview':
      return 'review';
    case 'stopped':
      return 'stopped';
    case 'activityObserved':
      if (session.freshness === 'liveVerified' && now - session.lastSeenAt >= QUIET_AFTER_MS) {
        return 'quiet';
      }
      // The main turn paused while the provider still reports work in flight: not finished.
      if (session.agents.length > 0) return 'agents';
      return session.awaitsTasks ? 'tasks' : 'activity';
    case 'unknown':
      return 'unknown';
  }
}

/** A `LastKnown` session speaks in the past tense (DASHBOARD §5). */
export function lastKnownLabel(i18n: I18n, session: SessionView, now: number): string | undefined {
  if (session.freshness !== 'lastKnown') return undefined;
  const kind = sessionStatus(session, now);
  switch (kind) {
    case 'permission':
    case 'question':
    case 'attention':
    case 'review':
    case 'agents':
    case 'tasks':
    case 'activity':
    case 'stopped':
      return i18n.t(`lastKnown.${kind}`);
    default:
      return undefined;
  }
}

/** The status line of a card or the drawer: past tense for a previous run, a count for agents. */
export function sessionLabel(i18n: I18n, session: SessionView, now: number): string {
  const kind = sessionStatus(session, now);
  const past = lastKnownLabel(i18n, session, now);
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
export function statusSentence(i18n: I18n, session: SessionView, now: number): string {
  const kind = sessionStatus(session, now);
  // Neither an interrupt nor silence proves that the subagents finished.
  if (session.agents.length > 0 && (kind === 'stopped' || kind === 'quiet')) {
    return i18n.t(`sentence.${kind}Agents`);
  }
  // Asked in plain text while its own work goes on: the agent isn't only waiting.
  if (kind === 'question' && (session.agents.length > 0 || session.awaitsTasks)) {
    return i18n.t('sentence.questionBackground');
  }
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
  const kind = sessionStatus(session, now);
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
    case 'stopped':
    case 'ended': {
      const since = session.stateChangedAt ?? session.lastSeenAt;
      return at(since, relative(i18n, since, now));
    }
    case 'agents':
    case 'tasks':
    case 'activity': {
      const seen = session.lastActivity?.at ?? session.lastSeenAt;
      return at(seen, relative(i18n, seen, now));
    }
    case 'quiet':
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

export function sessionKey(session: SessionRef): string {
  return `${session.provider}:${session.sessionId}`;
}

export function refOf(session: SessionRef): SessionRef {
  return { provider: session.provider, sessionId: session.sessionId };
}

/**
 * The user's name for a session, else the title its provider shows, else its stable number in the
 * project ("Session 2"). Provider ids never reach the normal interface (KL-014G.2 §8).
 */
export function sessionName(
  i18n: I18n,
  session: Pick<SessionView, 'name' | 'title' | 'number'>,
): string {
  const name = session.name ?? session.title;
  if (name !== null) return name;
  return session.number === null
    ? i18n.t('session.unnumbered')
    : i18n.t('session.number', { number: session.number });
}

// Current sessions, the last known ones and the history (KL-014G.2 §9)

/**
 * Open as far as Klauvie can verify: seen in this run and not ended. A state the provider never
 * reported still counts ("Status unknown"), and so does a silent one ("No recent signal"): nothing
 * is closed because of time alone.
 */
export function isCurrent(session: SessionView): boolean {
  return session.lifecycle === 'observed' && session.freshness === 'liveVerified';
}

/** The sessions of the Sessions screen: every live section plus live sessions of unknown state. */
export function currentSessions(view: DashboardView): SessionView[] {
  return [
    ...view.sections.waiting.sessions,
    ...view.sections.review.sessions,
    ...view.sections.activity.sessions,
    ...view.sections.other.sessions.filter(isCurrent),
  ];
}

/** Finished sessions, and sessions of an earlier run whose state was never known. */
export function historySessions(view: DashboardView): SessionView[] {
  return view.sections.other.sessions.filter((session) => !isCurrent(session));
}

const STATUS_RANK: Record<StatusKind, number> = {
  permission: 0,
  question: 0,
  attention: 0,
  review: 1,
  agents: 2,
  tasks: 2,
  activity: 3,
  stopped: 4,
  quiet: 5,
  unknown: 6,
  ended: 7,
};

/** What needs the user first, then the most recent. */
export function byUrgency(now: number): (a: SessionView, b: SessionView) => number {
  return (a, b) =>
    STATUS_RANK[sessionStatus(a, now)] - STATUS_RANK[sessionStatus(b, now)] ||
    b.lastSeenAt - a.lastSeenAt;
}

export interface ProjectGroup {
  /** Stable while the project exists: its key, never shown. */
  key: string;
  title: string;
  /** The project's name is not known. */
  unnamed: boolean;
  sessions: SessionView[];
}

/**
 * Sessions grouped by project folder. Namesake folders stay apart and get a number after their
 * name, since paths are never shown. Groups keep the order of `sessions`: the group of the first
 * session comes first.
 */
export function projectGroups(i18n: I18n, sessions: readonly SessionView[]): ProjectGroup[] {
  const groups = new Map<string, ProjectGroup>();
  for (const session of sessions) {
    const key = session.projectKey ?? `unknown:${session.projectName ?? ''}`;
    let group = groups.get(key);
    if (!group) {
      group = {
        key,
        title: projectTitle(i18n, session),
        unnamed: session.projectName === null,
        sessions: [],
      };
      groups.set(key, group);
    }
    group.sessions.push(session);
  }
  const list = [...groups.values()];
  // Namesake folders are numbered by their key, so a number stays with its folder while the
  // urgency order changes.
  const byTitle = new Map<string, ProjectGroup[]>();
  for (const group of list) byTitle.set(group.title, [...(byTitle.get(group.title) ?? []), group]);
  for (const [name, namesakes] of byTitle) {
    if (namesakes.length < 2) continue;
    [...namesakes]
      .sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0))
      .forEach((group, index) => {
        group.title = i18n.t('project.namesake', { name, number: index + 1 });
      });
  }
  return list;
}

/** Search over the words the user sees: project, session name and provider. */
export function matchesSearch(
  i18n: I18n,
  session: SessionView,
  providerName: string,
  query: string,
): boolean {
  const needle = query.trim().toLocaleLowerCase(i18n.locale);
  if (needle === '') return true;
  return [projectTitle(i18n, session), sessionName(i18n, session), providerName].some((text) =>
    text.toLocaleLowerCase(i18n.locale).includes(needle),
  );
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

/** Orders two receipts by when they were given out. */
export function compareReceipts(a: string, b: string): number {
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
 * is history: it stays in the notification list, but no longer claims the agent is waiting. The
 * same goes for a finished reply whose session is at work again. When the session is not known the
 * note is kept, because nothing proves it was resolved.
 */
export function isStillWaiting(item: NotificationItem, session: SessionView | undefined): boolean {
  if (session === undefined || session.state.kind === item.kind.kind) return true;
  return item.kind.kind === 'readyToReview' && !isCurrent(session);
}

/**
 * The newest question or permission request among one session's notes. The session's state tells
 * that it waits, not for which note, so only this one may be presented as the current wait.
 */
export function newestAttention(
  notifications: readonly NotificationItem[],
): NotificationItem | undefined {
  return notifications.filter((item) => item.kind.kind === 'needsAttention').sort(newestFirst)[0];
}

/**
 * Each session's most important unread notification, keyed by `sessionKey`. With `sessions`, an
 * unread note that its session has outdated (`isStillWaiting`) is skipped (never read or
 * dismissed), so a newer note of the same session can take its place.
 */
export function bestUnread(
  notifications: readonly NotificationItem[],
  sessions?: ReadonlyMap<string, SessionView>,
): Map<string, NotificationItem> {
  return bestPerSession(notifications, (item) => {
    if (!isUnread(item)) return false;
    return !sessions || isStillWaiting(item, sessions.get(sessionKey(item)));
  });
}

/**
 * A note that belongs on the desk: an unread one, as for `bestUnread`, or a read P1 whose session
 * still waits in this run. Reading a question or a permission request is not answering it
 * (KL-014G.2), so the note stays until the session moves on or the note is dismissed.
 */
export function belongsOnDesk(item: NotificationItem, session: SessionView | undefined): boolean {
  if (item.dismissedAt !== null) return false;
  if (item.readAt === null) return isStillWaiting(item, session);
  return (
    item.priority === 'p1' &&
    item.kind.kind === 'needsAttention' &&
    session !== undefined &&
    session.freshness !== 'lastKnown' &&
    session.state.kind === 'needsAttention'
  );
}

function bestPerSession(
  notifications: readonly NotificationItem[],
  keep: (item: NotificationItem) => boolean,
): Map<string, NotificationItem> {
  const best = new Map<string, NotificationItem>();
  for (const item of notifications) {
    if (!keep(item)) continue;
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
  const candidates = sessions
    ? bestPerSession(notifications, (item) => belongsOnDesk(item, sessions.get(sessionKey(item))))
    : bestUnread(notifications);
  const ordered = [...candidates.values()].sort((a, b) => group(a) - group(b) || newestFirst(a, b));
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
