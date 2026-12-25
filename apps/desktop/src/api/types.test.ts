// Contract test: the crate's sample JSONs (crates/klauvie-app/tests/contract) must match the
// TypeScript mirror field for field. A renamed or added Rust field fails here.
import { describe, expect, it } from 'vitest';

import centerSample from '../../../../crates/klauvie-app/tests/contract/center.sample.json';
import dashboardSample from '../../../../crates/klauvie-app/tests/contract/dashboard.sample.json';
import environmentSample from '../../../../crates/klauvie-app/tests/contract/environment.sample.json';
import notificationsSample from '../../../../crates/klauvie-app/tests/contract/session-notifications.sample.json';
import onboardingSample from '../../../../crates/klauvie-app/tests/contract/onboarding.sample.json';
import popupLimitSample from '../../../../crates/klauvie-app/tests/contract/popup-limit.sample.json';
import popupSample from '../../../../crates/klauvie-app/tests/contract/popup.sample.json';
import usageSample from '../../../../crates/klauvie-app/tests/contract/usage.sample.json';
import trustSample from '../../../../crates/klauvie-app/tests/contract/trust.sample.json';
import { isPopupView } from './client';
import type {
  ActivityView,
  CapabilityOption,
  CenterCounts,
  CenterItem,
  CenterProject,
  CenterView,
  PopupView,
  DashboardView,
  BridgeTargetView,
  EnvironmentView,
  FoundConfigurationView,
  HealthView,
  NotificationContent,
  NotificationCountView,
  NotificationItem,
  OnboardingView,
  QuestionOption,
  QuestionView,
  SectionView,
  SessionCountView,
  SessionNotificationsView,
  RunningAgentView,
  SessionView,
  TrustCandidateView,
  TrustRecordView,
  TrustView,
  AccountUsageView,
  LimitNoticeView,
  ProviderUsageView,
  UsageView,
  UsageWindowView,
} from './types';

type Keys<T> = Record<keyof T, true>;

const keys = <T>(spec: Keys<T>) => Object.keys(spec).sort();
const fieldsOf = (value: unknown) => Object.keys(value as object).sort();

const DASHBOARD = keys<DashboardView>({
  revision: true,
  health: true,
  provider: true,
  sections: true,
  sessionCounts: true,
  notificationCounts: true,
  notifications: true,
  moreNotifications: true,
  pendingSummary: true,
});
const HEALTH = keys<HealthView>({
  phase: true,
  storage: true,
  ipc: true,
  claude: true,
  codex: true,
  maintenanceFailed: true,
  quarantinedRecoveryCopies: true,
  startupFailed: true,
  trustLoadFailed: true,
});
const SECTION = keys<SectionView>({ sessions: true, total: true, more: true });
const SESSION = keys<SessionView>({
  provider: true,
  sessionId: true,
  projectName: true,
  workspace: true,
  configurationId: true,
  state: true,
  lifecycle: true,
  lastSeenAt: true,
  stateChangedAt: true,
  lastActivity: true,
  freshness: true,
  unreadNotifications: true,
  activeNotifications: true,
  agents: true,
  awaitsTasks: true,
  number: true,
  name: true,
  title: true,
  projectKey: true,
});
const AGENT = keys<RunningAgentView>({ kind: true, name: true });
const ACTIVITY = keys<ActivityView>({ category: true, toolName: true, at: true });
const NOTIFICATION = keys<NotificationItem>({
  receipt: true,
  provider: true,
  sessionId: true,
  kind: true,
  priority: true,
  createdAt: true,
  readAt: true,
  dismissedAt: true,
  content: true,
});
type QuestionsContent = Extract<NotificationContent, { kind: 'questions' }>;
type PermissionContent = Extract<NotificationContent, { kind: 'permission' }>;
const QUESTIONS = keys<QuestionsContent>({ kind: true, questions: true, truncated: true });
const QUESTION = keys<QuestionView>({ header: true, text: true, options: true, multiSelect: true });
const OPTION = keys<QuestionOption>({ label: true, description: true });
const PERMISSION = keys<PermissionContent>({
  kind: true,
  tool: true,
  operation: true,
  target: true,
  program: true,
  detail: true,
  truncated: true,
});
const OPERATIONS = ['command', 'fileEdit', 'fileRead', 'search', 'other'];
const SESSION_COUNT = keys<SessionCountView>({
  provider: true,
  state: true,
  lifecycle: true,
  freshness: true,
  count: true,
});
const NOTIFICATION_COUNT = keys<NotificationCountView>({
  provider: true,
  kind: true,
  priority: true,
  read: true,
  dismissed: true,
  count: true,
});
const CENTER = keys<CenterView>({
  revision: true,
  items: true,
  total: true,
  more: true,
  canGrow: true,
  through: true,
  counts: true,
  totals: true,
  projects: true,
});
const CENTER_ITEM = keys<CenterItem>({ notification: true, projectName: true });
const POPUP = keys<PopupView>({
  id: true,
  priority: true,
  kind: true,
  provider: true,
  project: true,
  limit: true,
  more: true,
});
const LIMIT_NOTICE = keys<LimitNoticeView>({
  kind: true,
  provider: true,
  account: true,
  periodMinutes: true,
  used: true,
  resetsAt: true,
});
const USAGE = keys<UsageView>({ revision: true, notices: true, providers: true });
const PROVIDER_USAGE = keys<ProviderUsageView>({ provider: true, accounts: true, gap: true });
const ACCOUNT_USAGE = keys<AccountUsageView>({ number: true, readAt: true, windows: true });
const USAGE_WINDOW = keys<UsageWindowView>({
  periodMinutes: true,
  used: true,
  resetsAt: true,
  readAt: true,
});
const CENTER_COUNTS = keys<CenterCounts>({ unread: true, read: true, dismissed: true });
const CENTER_PROJECT = keys<CenterProject>({ name: true, count: true });
const SESSION_NOTIFICATIONS = keys<SessionNotificationsView>({
  revision: true,
  provider: true,
  sessionId: true,
  session: true,
  active: true,
  activeTotal: true,
  moreActive: true,
  dismissed: true,
  dismissedTotal: true,
  moreDismissed: true,
});
const ONBOARDING = keys<OnboardingView>({
  status: true,
  step: true,
  skipped: true,
  newerAvailable: true,
});
const ENVIRONMENT = keys<EnvironmentView>({
  claudeCode: true,
  claudeCodeExtension: true,
  codex: true,
  codexExtension: true,
  vsCode: true,
  bridge: true,
  bridgeTargets: true,
  configurations: true,
  unreadable: true,
});
const BRIDGE_TARGET = keys<BridgeTargetView>({ editor: true, state: true });
const FOUND_CONFIGURATION = keys<FoundConfigurationView>({
  provider: true,
  configurationId: true,
  scope: true,
  hooks: true,
});
const TRUST = keys<TrustView>({
  contractVersion: true,
  records: true,
  candidates: true,
  unreadable: true,
  loadFailed: true,
  claudeLimits: true,
});
const TRUST_RECORD = keys<TrustRecordView>({
  provider: true,
  configurationId: true,
  scope: true,
  surface: true,
  directory: true,
  approvedAt: true,
  contractVersion: true,
  validity: true,
  status: true,
  selected: true,
  active: true,
  withdrawn: true,
});
const TRUST_CANDIDATE = keys<TrustCandidateView>({
  provider: true,
  configurationId: true,
  scope: true,
  directory: true,
  status: true,
  liveVerified: true,
  health: true,
  providerReviewMayBeRequired: true,
  receiverAuthenticated: true,
  timeLimitOutdated: true,
  capabilities: true,
  trusted: true,
  statusLine: true,
  limitsPlugin: true,
});
const CAPABILITY = keys<CapabilityOption>({ capability: true, vsCodePanel: true, cli: true });

const DECIMAL = /^\d{1,20}$/;

/** Checks one notification and returns its content kind ("none" without content). */
function checkNotification(item: NotificationItem): string {
  expect(fieldsOf(item)).toEqual(NOTIFICATION);
  const content = item.content;
  if (content === null) return 'none';
  if (content.kind === 'questions') {
    expect(fieldsOf(content)).toEqual(QUESTIONS);
    for (const question of content.questions) {
      expect(fieldsOf(question)).toEqual(QUESTION);
      for (const option of question.options) expect(fieldsOf(option)).toEqual(OPTION);
    }
  } else {
    expect(fieldsOf(content)).toEqual(PERMISSION);
    expect(OPERATIONS).toContain(content.operation);
  }
  return content.kind;
}

describe('contract samples match the TypeScript types', () => {
  it('dashboard', () => {
    const view = dashboardSample as unknown as DashboardView;
    expect(fieldsOf(view)).toEqual(DASHBOARD);
    expect(fieldsOf(view.health)).toEqual(HEALTH);
    expect(view.revision).toMatch(DECIMAL);
    expect(Object.keys(view.sections).sort()).toEqual(
      ['activity', 'lastKnown', 'other', 'review', 'waiting'].sort(),
    );
    const sessions = Object.values(view.sections).flatMap((section) => {
      expect(fieldsOf(section)).toEqual(SECTION);
      return section.sessions;
    });
    expect(sessions.length).toBeGreaterThan(0);
    for (const session of sessions) {
      expect(fieldsOf(session)).toEqual(SESSION);
      if (session.lastActivity) expect(fieldsOf(session.lastActivity)).toEqual(ACTIVITY);
      for (const agent of session.agents) expect(fieldsOf(agent)).toEqual(AGENT);
    }
    for (const row of view.sessionCounts) expect(fieldsOf(row)).toEqual(SESSION_COUNT);
    for (const row of view.notificationCounts) expect(fieldsOf(row)).toEqual(NOTIFICATION_COUNT);
    for (const item of view.notifications) {
      checkNotification(item);
      expect(item.receipt).toMatch(DECIMAL);
    }
  });

  it('64-bit values survive as exact decimal strings', () => {
    const view = dashboardSample as unknown as DashboardView;
    // Larger than Number.MAX_SAFE_INTEGER: a number would have lost precision.
    expect(BigInt(view.revision)).toBe(9007199254740993n);
    expect(view.notifications[0]?.receipt).toBe('9223372036854775807');
  });

  it('session notifications', () => {
    const view = notificationsSample as unknown as SessionNotificationsView;
    expect(fieldsOf(view)).toEqual(SESSION_NOTIFICATIONS);
    if (view.session) expect(fieldsOf(view.session)).toEqual(SESSION);
    const kinds = [...view.active, ...view.dismissed].map(checkNotification);
    // Both content shapes are in the samples, so a renamed field of either fails here.
    expect(kinds).toEqual(expect.arrayContaining(['questions', 'permission']));
  });

  it('notification centre', () => {
    const view = centerSample as unknown as CenterView;
    expect(fieldsOf(view)).toEqual(CENTER);
    expect(view.revision).toMatch(DECIMAL);
    expect(view.through).toMatch(DECIMAL);
    expect(fieldsOf(view.counts)).toEqual(CENTER_COUNTS);
    expect(fieldsOf(view.totals)).toEqual(CENTER_COUNTS);
    expect(view.projects.length).toBeGreaterThan(0);
    for (const project of view.projects) expect(fieldsOf(project)).toEqual(CENTER_PROJECT);
    expect(view.items.length).toBeGreaterThan(0);
    for (const item of view.items) {
      expect(fieldsOf(item)).toEqual(CENTER_ITEM);
      checkNotification(item.notification);
    }
  });

  it('desktop popup', () => {
    const view = popupSample as unknown as PopupView;
    expect(fieldsOf(view)).toEqual(POPUP);
    expect(view.id).toMatch(DECIMAL);
    expect(isPopupView(view)).toBe(true);
  });

  it('plan limit popup', () => {
    const view = popupLimitSample as unknown as PopupView;
    expect(fieldsOf(view)).toEqual(POPUP);
    expect(fieldsOf(view.limit!)).toEqual(LIMIT_NOTICE);
    expect(isPopupView(view)).toBe(true);
  });

  it('plan limits', () => {
    const view = usageSample as unknown as UsageView;
    expect(fieldsOf(view)).toEqual(USAGE);
    expect(view.revision).toMatch(DECIMAL);
    expect(view.providers.map((entry) => entry.provider)).toEqual(['claude', 'codex']);
    for (const entry of view.providers) {
      expect(fieldsOf(entry)).toEqual(PROVIDER_USAGE);
      for (const account of entry.accounts) {
        expect(fieldsOf(account)).toEqual(ACCOUNT_USAGE);
        for (const window of account.windows) expect(fieldsOf(window)).toEqual(USAGE_WINDOW);
      }
    }
  });

  it('first setup', () => {
    const progress = onboardingSample as unknown as OnboardingView;
    expect(fieldsOf(progress)).toEqual(ONBOARDING);
    const found = environmentSample as unknown as EnvironmentView;
    expect(fieldsOf(found)).toEqual(ENVIRONMENT);
    expect(found.configurations.length).toBeGreaterThan(0);
    for (const config of found.configurations)
      expect(fieldsOf(config)).toEqual(FOUND_CONFIGURATION);
    expect(found.bridgeTargets.length).toBeGreaterThan(0);
    for (const target of found.bridgeTargets) expect(fieldsOf(target)).toEqual(BRIDGE_TARGET);
  });

  it('panel trust', () => {
    const view = trustSample as unknown as TrustView;
    expect(fieldsOf(view)).toEqual(TRUST);
    expect(view.records.length).toBeGreaterThan(0);
    expect(view.candidates.length).toBeGreaterThan(0);
    for (const record of view.records) expect(fieldsOf(record)).toEqual(TRUST_RECORD);
    for (const candidate of view.candidates) {
      expect(fieldsOf(candidate)).toEqual(TRUST_CANDIDATE);
      for (const option of candidate.capabilities) expect(fieldsOf(option)).toEqual(CAPABILITY);
    }
  });
});
