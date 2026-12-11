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

import type {
  ActivityCategory,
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
import type { StatusKind } from './status';
import { absolute, clock, duration, relative } from './time';

export const SECTION_ORDER: readonly SectionKind[] = [
  'waiting',
  'review',
  'activity',
  'lastKnown',
  'other',
];

export interface SectionMeta {
  /** Heading of the section in the list. */
  heading: string;
  /** Segment label and its short form below 790 px. */
  label: string;
  shortLabel: string;
  icon: LucideIcon;
  accent: SegmentAccent;
  description?: string;
}

export const SECTION_META: Record<SectionKind, SectionMeta> = {
  waiting: {
    heading: 'Seni bekleyenler',
    label: 'Seni bekleyenler',
    shortLabel: 'Bekleyen',
    icon: Hourglass,
    accent: 'warning',
  },
  review: {
    heading: 'İncelemeye hazır',
    label: 'İncelemeye hazır',
    shortLabel: 'İnceleme',
    icon: Eye,
    accent: 'review',
  },
  activity: {
    heading: 'Etkinlik görülen',
    label: 'Etkinlik',
    shortLabel: 'Etkinlik',
    icon: Activity,
    accent: 'active',
  },
  lastKnown: {
    heading: 'Önceki çalıştırmadan · son bilinen',
    label: 'Son bilinen',
    shortLabel: 'Son bilinen',
    icon: History,
    accent: 'secondary',
    description:
      'Klauvie yeniden başlatıldı. Bu oturumlardan henüz yeni olay gelmedi; durumları değişmiş olabilir.',
  },
  other: {
    heading: 'Diğer',
    label: 'Diğer',
    shortLabel: 'Diğer',
    icon: CircleDashed,
    accent: 'secondary',
  },
};

export const ALL_META = { label: 'Tümü', shortLabel: 'Tümü', icon: Layers } as const;

export const ACTIVITY_LABEL: Record<ActivityCategory, string> = {
  fileRead: 'Dosya okuma',
  fileEdit: 'Dosya düzenleme',
  commandExecution: 'Komut',
  search: 'Arama',
  toolActivity: 'Araç kullanımı',
  other: 'Diğer etkinlik',
};

/** Status shown for a session. An ended session is "Oturum sona erdi", whatever its state. */
export function sessionStatus(session: SessionView): StatusKind {
  if (session.lifecycle === 'ended') return 'ended';
  switch (session.state.kind) {
    case 'needsAttention':
      return session.state.attention === 'other' ? 'attention' : session.state.attention;
    case 'readyToReview':
      return 'review';
    case 'activityObserved':
      return 'activity';
    case 'unknown':
      return 'unknown';
  }
}

const LAST_KNOWN_LABEL: Partial<Record<StatusKind, string>> = {
  permission: 'Yeniden başlatmadan önce: izin bekliyordu',
  question: 'Yeniden başlatmadan önce: yanıtını bekliyordu',
  attention: 'Yeniden başlatmadan önce: ilgini bekliyordu',
  review: 'Yeniden başlatmadan önce: incelemeye hazırdı',
  activity: 'Yeniden başlatmadan önce: etkinlik görülmüştü',
};

/** A `LastKnown` session speaks in the past tense (DASHBOARD §5). */
export function lastKnownLabel(session: SessionView): string | undefined {
  if (session.freshness !== 'lastKnown') return undefined;
  return LAST_KNOWN_LABEL[sessionStatus(session)];
}

export function activityLabel(session: SessionView): string | undefined {
  const category = session.lastActivity?.category;
  return category ? ACTIVITY_LABEL[category] : undefined;
}

/** One-sentence explanation in the drawer (DASHBOARD §4). */
export const STATUS_SENTENCE: Record<StatusKind, string> = {
  permission: 'Ajan devam etmek için senin iznini bekliyor.',
  question: 'Ajan sana bir soru sordu ve yanıtını bekliyor.',
  attention: 'Ajan senin ilgini bekliyor.',
  review:
    'Ajan durdu; sonucu gözden geçirebilirsin. Bu, görevin başarıyla bittiği anlamına gelmez.',
  activity: 'Bu oturumda en son bir etkinlik görüldü. Ajanın şu an çalıştığını göstermez.',
  unknown: 'Klauvie bu oturumun durumunu bilmiyor. Desteklenen bir olay geldiğinde güncellenir.',
  ended: 'Bu oturum sona erdi. Yeni olay beklenmiyor.',
};

export function statusSentence(session: SessionView): string {
  const kind = sessionStatus(session);
  const category = activityLabel(session);
  if (kind === 'activity' && category) {
    return `Bu oturumda en son ${category.toLocaleLowerCase('tr-TR')} görüldü. Ajanın şu an çalıştığını göstermez.`;
  }
  return STATUS_SENTENCE[kind];
}

export interface TimeLabel {
  text: string;
  title: string;
}

/** The card's single time value (DASHBOARD §6.4). */
export function cardTime(session: SessionView, now: number): TimeLabel {
  const kind = sessionStatus(session);
  const at = (value: number, text: string): TimeLabel => ({ text, title: absolute(value) });
  if (session.freshness === 'lastKnown') {
    return at(session.lastSeenAt, relative(session.lastSeenAt, now));
  }
  switch (kind) {
    case 'permission':
    case 'question':
    case 'attention': {
      const since = session.stateChangedAt ?? session.lastSeenAt;
      return {
        text: duration(since, now),
        title: `Bu durumda geçen süre · başlangıç ${absolute(since)}`,
      };
    }
    case 'review':
    case 'ended': {
      const since = session.stateChangedAt ?? session.lastSeenAt;
      return at(since, relative(since, now));
    }
    case 'activity': {
      const seen = session.lastActivity?.at ?? session.lastSeenAt;
      return at(seen, relative(seen, now));
    }
    case 'unknown':
      return at(session.lastSeenAt, `son olay ${relative(session.lastSeenAt, now)}`);
  }
}

/** "14:16" today, a full date otherwise. */
export function whenLabel(at: number, now: number): string {
  return new Date(at).toDateString() === new Date(now).toDateString() ? clock(at) : absolute(at);
}

/** Drawer time line: "12 dk · başlangıç 14:16" for waiting, "Başlangıç 14:16" otherwise. */
export function drawerTime(session: SessionView, now: number): string {
  if (session.stateChangedAt === null) return `Son olay ${whenLabel(session.lastSeenAt, now)}`;
  const start = whenLabel(session.stateChangedAt, now);
  const waiting = session.state.kind === 'needsAttention' && session.lifecycle === 'observed';
  if (waiting && session.freshness === 'liveVerified') {
    return `${duration(session.stateChangedAt, now)} · başlangıç ${start}`;
  }
  return `Başlangıç ${start}`;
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
export const KIND_LABEL: Record<StatusKind, string> = {
  permission: 'İzin isteği',
  question: 'Soru',
  attention: 'İlgi isteği',
  review: 'İncelemeye hazır',
  activity: 'Etkinlik',
  unknown: 'Bildirim',
  ended: 'Bildirim',
};

/**
 * Vie's sentence on a note (VIE_CHARACTER §5.1, Dengeli voice). It is voice only: every fact is
 * also on the note's status line. No durations, no "done", no urgency.
 */
export const NOTE_SAYS: Partial<Record<StatusKind, string>> = {
  permission: 'İznini bekliyor. Karar senin.',
  question: 'Sana bir sorusu var.',
  attention: 'Senin ilgini bekliyor.',
  review: 'Durdu. Bir göz atar mısın?',
};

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

/**
 * Desk order: P1 first, the longest waiting first; then P2, newest first. One note per session:
 * its most important unread notification.
 */
export function deskOrder(a: NotificationItem, b: NotificationItem): number {
  if (a.priority !== b.priority) return a.priority === 'p1' ? -1 : 1;
  if (a.priority === 'p1') {
    return a.createdAt - b.createdAt || compareReceipts(a.receipt, b.receipt);
  }
  return newestFirst(a, b);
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
  const ordered = [...bestUnread(notifications, sessions).values()].sort(deskOrder);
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

export function projectTitle(session: Pick<SessionView, 'projectName'> | undefined): string {
  return session?.projectName ?? 'Bilinmeyen çalışma alanı';
}

/** Orders two 64-bit decimal strings. */
export function compareRevisions(a: string, b: string): number {
  return compareReceipts(a, b);
}
