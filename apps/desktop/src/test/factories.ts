// Test-only builders for backend views. Never imported by production code.
import type {
  DashboardView,
  HealthView,
  NotificationContent,
  NotificationItem,
  QuestionView,
  SectionKind,
  SectionView,
  SessionCountView,
  SessionView,
} from '../api/types';

export const NOW = new Date(2026, 11, 10, 14, 28, 0).getTime();
export const MINUTE = 60_000;

export function session(overrides: Partial<SessionView> = {}): SessionView {
  return {
    provider: 'claude',
    sessionId: 'a3f9c2d1-0000-4000-8000-000000000001',
    projectName: 'klauvie',
    workspace: 'C:\\work\\klauvie',
    configurationId: null,
    state: { kind: 'needsAttention', attention: 'permission' },
    lifecycle: 'observed',
    lastSeenAt: NOW - 12 * MINUTE,
    stateChangedAt: NOW - 12 * MINUTE,
    lastActivity: null,
    freshness: 'liveVerified',
    unreadNotifications: 0,
    activeNotifications: 0,
    agents: [],
    awaitsTasks: false,
    number: 1,
    name: null,
    title: null,
    projectKey: 'c:\\work\\klauvie',
    ...overrides,
  };
}

let receipt = 100;

export function notification(overrides: Partial<NotificationItem> = {}): NotificationItem {
  receipt += 1;
  return {
    receipt: String(receipt),
    provider: 'claude',
    sessionId: 'a3f9c2d1-0000-4000-8000-000000000001',
    kind: { kind: 'needsAttention', attention: 'permission' },
    priority: 'p1',
    createdAt: NOW - 12 * MINUTE,
    readAt: null,
    dismissedAt: null,
    content: null,
    ...overrides,
  };
}

export function question(overrides: Partial<QuestionView> = {}): QuestionView {
  return {
    header: 'Storage',
    text: 'Which storage should the cache use?',
    options: [
      { label: 'SQLite', description: 'One local file' },
      { label: 'Memory', description: null },
    ],
    multiSelect: false,
    ...overrides,
  };
}

export function questions(
  list: QuestionView[] = [question()],
  truncated = false,
): NotificationContent {
  return { kind: 'questions', questions: list, truncated };
}

export function permission(
  overrides: Partial<Extract<NotificationContent, { kind: 'permission' }>> = {},
): NotificationContent {
  return {
    kind: 'permission',
    tool: 'Bash',
    operation: 'command',
    target: null,
    program: 'cargo',
    detail: 'Run the workspace tests',
    truncated: false,
    ...overrides,
  };
}

export function health(overrides: Partial<HealthView> = {}): HealthView {
  return {
    phase: 'monitoringReady',
    storage: 'healthy',
    ipc: { kind: 'ready' },
    claude: 'verifiedPanelDelivery',
    codex: 'authenticatedLocalTransport',
    maintenanceFailed: false,
    quarantinedRecoveryCopies: 0,
    startupFailed: false,
    trustLoadFailed: false,
    ...overrides,
  };
}

const empty = (): SectionView => ({ sessions: [], total: 0, more: false });

export function dashboard(
  overrides: Partial<Omit<DashboardView, 'sections'>> & {
    sections?: Partial<Record<SectionKind, SessionView[] | SectionView>>;
  } = {},
): DashboardView {
  const { sections = {}, ...rest } = overrides;
  const built = {
    waiting: empty(),
    review: empty(),
    activity: empty(),
    lastKnown: empty(),
    other: empty(),
  };
  for (const [kind, value] of Object.entries(sections) as [
    SectionKind,
    SessionView[] | SectionView,
  ][]) {
    built[kind] = Array.isArray(value)
      ? { sessions: value, total: value.length, more: false }
      : value;
  }
  return {
    revision: '1',
    health: health(),
    provider: 'all',
    sections: built,
    sessionCounts: [],
    notificationCounts: [],
    notifications: [],
    moreNotifications: false,
    pendingSummary: null,
    ...rest,
  };
}

/** Session count rows for the given sessions, as the backend groups them. */
export function counts(sessions: readonly SessionView[]): SessionCountView[] {
  return sessions.map((item) => ({
    provider: item.provider,
    state: item.state,
    lifecycle: item.lifecycle,
    freshness: item.freshness,
    count: 1,
  }));
}
