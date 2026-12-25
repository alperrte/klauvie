// TypeScript mirror of the Rust DTOs in crates/klauvie-app/src/dto.rs and error.rs.
// The contract test (types.test.ts) parses the crate's sample JSONs against these shapes.

/** 64-bit values cross the boundary as decimal strings; compare them as BigInt. */
export type Revision = string;
export type Receipt = string;
/** Milliseconds since the Unix epoch, always inside Number.MAX_SAFE_INTEGER. */
export type Millis = number;

export type ProviderId = 'claude' | 'codex';
export type ProviderFilter = 'all' | ProviderId;
export type SectionKind = 'waiting' | 'review' | 'activity' | 'lastKnown' | 'other';
export type NotificationList = 'active' | 'dismissed';

export interface SessionRef {
  provider: ProviderId;
  sessionId: string;
}

export type Attention = 'question' | 'permission' | 'other';

export type AgentState =
  | { kind: 'unknown' }
  | { kind: 'activityObserved' }
  | { kind: 'needsAttention'; attention: Attention }
  | { kind: 'readyToReview' }
  /** The user interrupted the main turn. Not a finish, and says nothing about its subagents. */
  | { kind: 'stopped' };

export type Lifecycle = 'observed' | 'ended';
export type Freshness = 'lastKnown' | 'liveVerified';
export type ActivityCategory =
  'fileRead' | 'fileEdit' | 'commandExecution' | 'search' | 'toolActivity' | 'other';

export interface ActivityView {
  category: ActivityCategory;
  toolName: string | null;
  at: Millis;
}

export type AgentKind = 'subagent' | 'workflow' | 'teammate' | 'cloudSession';

/** A subagent or other background agent still running under its parent session. */
export interface RunningAgentView {
  kind: AgentKind;
  /** The provider's agent type or workflow name; shown as received. */
  name: string | null;
}

export interface SessionView {
  provider: ProviderId;
  sessionId: string;
  projectName: string | null;
  workspace: string | null;
  configurationId: string | null;
  state: AgentState;
  lifecycle: Lifecycle;
  lastSeenAt: Millis;
  stateChangedAt: Millis | null;
  lastActivity: ActivityView | null;
  freshness: Freshness;
  unreadNotifications: number;
  activeNotifications: number;
  /** Agents the provider still reports in flight under this session. */
  agents: RunningAgentView[];
  /** Work the session waits for runs in the background: a command, a monitor or a workflow. */
  awaitsTasks: boolean;
  /** Stable number within its project, kept from first sight ("Session 2"). */
  number: number | null;
  /** The user's own name for the session. Klauvie never fills it in. */
  name: string | null;
  /** What the provider calls the session, shown when the user gave it no name. */
  title: string | null;
  /** Groups the sessions of one folder; namesake folders elsewhere differ. Not shown. */
  projectKey: string | null;
}

export type NotificationKind =
  { kind: 'needsAttention'; attention: Attention } | { kind: 'readyToReview' };

export type Priority = 'p1' | 'p2';

export type PermissionOperation = 'command' | 'fileEdit' | 'fileRead' | 'search' | 'other';

export interface QuestionOption {
  label: string;
  description: string | null;
}

export interface QuestionView {
  header: string | null;
  text: string;
  options: QuestionOption[];
  /** Null when the provider does not say (Codex has no such field). */
  multiSelect: boolean | null;
}

/**
 * Bounded, provider-originated content of an attention notification. It is shown as received and
 * never translated; `truncated` says Klauvie kept only part of it.
 */
export type NotificationContent =
  | { kind: 'questions'; questions: QuestionView[]; truncated: boolean }
  | {
      kind: 'permission';
      tool: string;
      operation: PermissionOperation;
      /** File name only, never a path. */
      target: string | null;
      program: string | null;
      detail: string | null;
      truncated: boolean;
    };

export interface NotificationItem {
  receipt: Receipt;
  provider: ProviderId;
  sessionId: string;
  kind: NotificationKind;
  priority: Priority;
  createdAt: Millis;
  readAt: Millis | null;
  dismissedAt: Millis | null;
  /** Null when the event carried no supported content: the generic texts are shown. */
  content: NotificationContent | null;
}

export type Phase = 'starting' | 'monitoringReady' | 'degraded' | 'shuttingDown' | 'stopped';
export type StorageHealth = 'healthy' | 'busy' | 'manualRetryRequired';
export type IpcHealth =
  | { kind: 'ready' }
  | { kind: 'disconnected' }
  | { kind: 'retrying'; attempt: number; delayMs: number }
  | { kind: 'unavailable' };
export type ProviderHealth =
  'unknown' | 'configured' | 'authenticatedLocalTransport' | 'verifiedPanelDelivery';

export interface HealthView {
  phase: Phase;
  storage: StorageHealth;
  ipc: IpcHealth;
  claude: ProviderHealth;
  codex: ProviderHealth;
  maintenanceFailed: boolean;
  quarantinedRecoveryCopies: number;
  startupFailed: boolean;
  trustLoadFailed: boolean;
}

export interface SessionCountView {
  provider: ProviderId;
  state: AgentState;
  lifecycle: Lifecycle;
  freshness: Freshness;
  count: number;
}

export interface NotificationCountView {
  provider: ProviderId;
  kind: NotificationKind;
  priority: Priority;
  read: boolean;
  dismissed: boolean;
  count: number;
}

export interface SectionView {
  sessions: SessionView[];
  total: number;
  more: boolean;
}

export type SectionsView = Record<SectionKind, SectionView>;

export interface DashboardView {
  revision: Revision;
  health: HealthView;
  provider: ProviderFilter;
  sections: SectionsView;
  sessionCounts: SessionCountView[];
  notificationCounts: NotificationCountView[];
  notifications: NotificationItem[];
  moreNotifications: boolean;
  pendingSummary: { count: number } | null;
}

export interface SessionNotificationsView {
  revision: Revision;
  provider: ProviderId;
  sessionId: string;
  session: SessionView | null;
  active: NotificationItem[];
  activeTotal: number;
  moreActive: boolean;
  dismissed: NotificationItem[];
  dismissedTotal: number;
  moreDismissed: boolean;
}

export interface MutationOutcome {
  changed: boolean;
}

/** What a forget deletes: one finished session, or every finished session not open now. */
export type ForgetTarget = { kind: 'session'; session: SessionRef } | { kind: 'history' };

/** How long finished history is kept: 7 days (the default) or 30 days. */
export type Retention = 'seven' | 'thirty';

// Notification centre (KL-011; crates/klauvie-app/src/dto/center.rs).

/**
 * Which states a read covers. A dismissed notification is dismissed whether or not it was read.
 * The centre shows two tabs: `unread` ("New") and `earlier` (read or dismissed).
 */
export type CenterStatus = 'all' | 'unread' | 'read' | 'dismissed' | 'earlier';
export type CenterKind = 'question' | 'permission' | 'otherAttention' | 'readyToReview';

/** Which notifications a read or a bulk change covers. `since` is inclusive, `until` exclusive. */
export interface CenterFilterInput {
  status: CenterStatus;
  provider: ProviderFilter;
  /** A project display name from `CenterView.projects`, never a path. */
  project: string | null;
  kind: CenterKind | null;
  since: Millis | null;
  until: Millis | null;
  search: string | null;
}

export interface CenterQuery {
  filter: CenterFilterInput;
  /** How many notifications to load, newest first: 1 to 500. */
  limit: number;
}

export interface CenterCounts {
  unread: number;
  read: number;
  dismissed: number;
}

export interface CenterItem {
  notification: NotificationItem;
  projectName: string | null;
}

export interface CenterProject {
  name: string;
  count: number;
}

export interface CenterView {
  revision: Revision;
  items: CenterItem[];
  /** Notifications that match every filter, loaded or not. */
  total: number;
  more: boolean;
  canGrow: boolean;
  /** The newest receipt this read considered; a change on a filter names it. */
  through: Receipt | null;
  /** States under every filter except the status tab. */
  counts: CenterCounts;
  /** States of the whole history. */
  totals: CenterCounts;
  projects: CenterProject[];
}

export type ChangeAction = 'markRead' | 'markUnread' | 'dismiss' | 'delete';

export type ChangeTarget =
  | { kind: 'receipts'; receipts: Receipt[] }
  | { kind: 'matching'; filter: CenterFilterInput; through: Receipt };

export interface NotificationChange {
  action: ChangeAction;
  target: ChangeTarget;
}

export interface ChangeOutcome {
  /** Notifications this call changed. Stale or already changed ones are not counted. */
  affected: number;
  /** False when the time budget ended first: repeat the change to finish it. */
  complete: boolean;
}

// Panel trust (DESKTOP.md "PanelTrust").

export interface ConfigurationRef {
  provider: ProviderId;
  configurationId: string;
}

export type Scope = 'user' | 'project';
export type Surface = 'vsCodePanel' | 'cli';
export type Capability =
  | 'stop'
  | 'claudeWrite'
  | 'claudePermissionRequest'
  | 'claudeAskUserQuestion'
  | 'codexRequestUserInput'
  | 'subagents'
  | 'interrupt';
export type TrustValidity = 'valid' | 'needsReapproval' | 'unreadable';
export type ConnectionHealth =
  | 'notChecked'
  | 'checking'
  | 'configured'
  | 'verified'
  | 'needsRepair'
  | 'unknown'
  | 'disconnected';

/**
 * The one status of a connection that every screen shows, decided in Rust
 * (crates/klauvie-app/src/connection.rs). `undetermined` is never "not installed".
 */
export type ConnectionStatus =
  | 'checking'
  | 'undetermined'
  | 'notInstalled'
  | 'problem'
  | 'waitingForActivity'
  | 'approvalNeeded'
  | 'connected';

export interface TrustRecordView {
  provider: ProviderId;
  configurationId: string;
  scope: Scope | null;
  surface: Surface | null;
  directory: string;
  approvedAt: Millis;
  contractVersion: number;
  validity: TrustValidity;
  /** The same as the candidate's when the configuration was found. */
  status: ConnectionStatus;
  selected: Capability[];
  active: Capability[];
  withdrawn: Capability[];
}

export interface CapabilityOption {
  capability: Capability;
  vsCodePanel: boolean;
  cli: boolean;
}

export interface TrustCandidateView {
  provider: ProviderId;
  configurationId: string;
  scope: Scope;
  directory: string;
  status: ConnectionStatus;
  /** A real session delivered an event through exactly this hook in this run. */
  liveVerified: boolean;
  health: ConnectionHealth;
  providerReviewMayBeRequired: boolean;
  /** The check reached Klauvie's local receiver and it answered authenticated. */
  receiverAuthenticated: boolean;
  /** The hooks work but carry an older, shorter time limit that a repair would renew. */
  timeLimitOutdated: boolean;
  capabilities: CapabilityOption[];
  trusted: boolean;
  /** null where the provider has no status line Klauvie could read plan limits from. */
  statusLine: LimitSource | null;
  /** Klauvie's plugin in Claude Code, which reports plan limits from every kind of session. */
  limitsPlugin: LimitSource | null;
}

/** How one source of Claude's plan limits is set up. */
export type LimitSource = 'notInstalled' | 'installed' | 'outdated' | 'unreadable';

export interface TrustView {
  contractVersion: number;
  records: TrustRecordView[];
  candidates: TrustCandidateView[];
  /** Providers with a configuration folder that is there but could not be used. */
  unreadable: ProviderId[];
  loadFailed: boolean;
  claudeLimits: AccountLimits;
}

/**
 * Whether Klauvie asks the user's Claude account for its plan limits. A build that cannot ask
 * leaves the plugin and the status line of terminal sessions as the sources.
 */
export type AccountLimits = 'unavailable' | 'off' | 'on';

export interface TrustApproval {
  provider: ProviderId;
  configurationId: string;
  surface: Surface;
  capabilities: Capability[];
}

/** A change to a provider's own folder the user can ask for. */
export type SetupKind =
  | 'repairHooks'
  | 'removeHooks'
  | 'installStatusLine'
  | 'removeStatusLine'
  | 'installLimitsPlugin'
  | 'removeLimitsPlugin';

/** What a prepared change would do. Nothing has changed until its `planId` is confirmed. */
export interface SetupPlanView {
  planId: number;
  kind: SetupKind;
  provider: ProviderId;
  file: string;
  /** Provider event names, shown as the provider writes them. */
  added: string[];
  updated: string[];
  removed: string[];
  keepsBackup: boolean;
  /** The provider asks the user to trust changed hooks again. */
  providerReviewRequired: boolean;
  /** The user's own status line is kept, or put back by a removal. */
  keepsOwnStatusLine: boolean;
}

// Errors (crates/klauvie-app/src/error.rs). They never carry paths or payloads.

export type InputField =
  'receipt' | 'session' | 'configuration' | 'query' | 'range' | 'window' | 'selection' | 'name';
export type FolderProblem =
  'noWorkspace' | 'invalid' | 'networkLocation' | 'notFound' | 'openFailed' | 'unsupported';
/** Why a session's conversation was not shown. Nothing was opened then. */
export type SessionProblem =
  | 'noBridge'
  | 'noWindow'
  | 'elsewhere'
  | 'ambiguous'
  | 'noAnswer'
  | 'notFound'
  | 'notRunning'
  | 'notFocused'
  | 'notOpened'
  | 'unsupported';
export type TrustProblem =
  | 'notApproved'
  | 'healthNotVerified'
  | 'capabilityNotAllowed'
  | 'unsupportedDirectory'
  | 'configurationNotFound';

export type SetupProblem =
  | 'expired'
  | 'nothingToChange'
  | 'changed'
  | 'conflict'
  | 'invalidSettings'
  | 'forwarderMissing'
  | 'unsafeLocation'
  | 'fileAccess';

/** Why Klauvie Bridge is not in every VS Code the user agreed to. */
export type BridgeProblem = 'packageMissing' | 'noEditor' | 'refused' | 'unfinished';

export type OnboardingStep =
  | 'welcome'
  | 'preferences'
  | 'providers'
  | 'connections'
  | 'providerApproval'
  | 'verification'
  | 'celebration';

/**
 * `interrupted`: left unfinished before Klauvie was last closed. `notRequired`: Klauvie was already
 * in use before the first setup existed.
 */
export type OnboardingStatus =
  'notStarted' | 'inProgress' | 'interrupted' | 'completed' | 'skipped' | 'notRequired';

export interface OnboardingView {
  status: OnboardingStatus;
  step: OnboardingStep;
  skipped: OnboardingStep[];
  /** This Klauvie has a newer setup than the one the user finished or skipped. */
  newerAvailable: boolean;
}

/** `from` is the step on screen, so a late or doubled click is refused in Rust. */
export type OnboardingChange =
  | { kind: 'start' }
  | { kind: 'advance'; from: OnboardingStep }
  | { kind: 'skipStep'; from: OnboardingStep }
  | { kind: 'skipAll' }
  | { kind: 'complete' }
  | { kind: 'restart' };

/** `undetermined` must never be shown as "not installed". */
export type Presence = 'found' | 'notFound' | 'undetermined';

export type BridgePresence = 'current' | 'outdated' | 'missing' | 'undetermined';

export type EditorId = 'stable' | 'insiders';

/** One installed VS Code that Klauvie can add its extension to. */
export interface BridgeTargetView {
  editor: EditorId;
  state: BridgePresence;
}

export type HookPresence = 'absent' | 'installed' | 'broken' | 'unreadable';

export interface FoundConfigurationView {
  provider: ProviderId;
  configurationId: string;
  scope: Scope;
  hooks: HookPresence;
}

/** This copy of Klauvie. */
export interface AppInfo {
  version: string;
  channel: ReleaseChannel;
  updates: InstallSupport;
  /** The licence text, in English. */
  license: string;
}

/** Which versions this copy is told about; `development` was built from source, not published. */
export type ReleaseChannel = 'stable' | 'prerelease' | 'development';

/** What a check for a newer version found out. Never "up to date", only that nothing is newer. */
export type UpdateView =
  | { kind: 'noReleases' }
  | { kind: 'nothingNewer' }
  | {
      kind: 'newer';
      version: string;
      prerelease: boolean;
      /** The release notes as they were written on GitHub, shown as plain text. */
      notes: string | null;
    };

/** Whether this copy can install a newer one: not when built from source or without the key. */
export type InstallSupport = 'available' | 'development' | 'noKey';

export type InstallProblem =
  'unreachable' | 'notAvailable' | 'notVerified' | 'unexpectedSource' | 'tooLarge' | 'notStarted';

/** How far the installation of a newer version is. */
export type InstallView =
  | { kind: 'idle' }
  /** Sizes in bytes; the total is unknown until the server says it. */
  | { kind: 'downloading'; version: string; received: number; total: number | null }
  /** Downloaded and its signature checked, but not installed. */
  | { kind: 'ready'; version: string }
  | { kind: 'installing'; version: string }
  | { kind: 'failed'; version: string; reason: InstallProblem };

export type UpdateProblem = 'unreachable' | 'tooManyRequests' | 'unexpectedAnswer' | 'unsupported';

/** One of Klauvie's own pages. The backend knows the addresses. */
export type ProjectPage = 'repository' | 'releaseNotes' | 'newIssue';

/** What is installed. Says nothing about approval or a working connection. */
export interface EnvironmentView {
  claudeCode: Presence;
  claudeCodeExtension: Presence;
  codex: Presence;
  codexExtension: Presence;
  vsCode: Presence;
  bridge: BridgePresence;
  bridgeTargets: BridgeTargetView[];
  configurations: FoundConfigurationView[];
  /** Providers with a configuration folder that could not be read. */
  unreadable: ProviderId[];
}

export type AppError =
  | { kind: 'busy' }
  | { kind: 'timeout' }
  | { kind: 'shuttingDown' }
  | { kind: 'alreadyRunning' }
  | { kind: 'runtimeUnavailable' }
  | { kind: 'invalidInput'; field: InputField }
  | { kind: 'notFound' }
  | { kind: 'rateLimited' }
  | { kind: 'folder'; reason: FolderProblem }
  | { kind: 'session'; reason: SessionProblem }
  | { kind: 'trust'; reason: TrustProblem }
  | { kind: 'setup'; reason: SetupProblem }
  | { kind: 'bridge'; reason: BridgeProblem }
  | { kind: 'update'; reason: UpdateProblem }
  | { kind: 'pageNotOpened' }
  | { kind: 'onboardingMoved' }
  | { kind: 'storage' }
  | { kind: 'internal' };

// Desktop popup (KL-012; crates/klauvie-app/src/dto/popup.rs). It names what happened and where,
// never what the provider wrote: no question, option, command or path.

/** What the popup window shows now. */
export interface PopupView {
  /** What this popup stands for: a notification's receipt ("12") or a limit notice ("limit-5"). */
  id: PopupId;
  priority: Priority;
  kind: PopupKind;
  provider: ProviderId;
  /** The project's display name, or null when there is none (always null for a limit). */
  project: string | null;
  /** The limit this is about; null for a notification. */
  limit: LimitNoticeView | null;
  /** Notifications waiting behind this one (they stay in the notification centre). */
  more: number;
}

export type PopupId = string;
export type PopupKind = CenterKind | LimitKind;

// Plan limits (crates/klauvie-app/src/dto/usage.rs). Only what a provider reported.

export type LimitKind = 'limitWarning' | 'limitReached' | 'limitRenewed';

/** One limit notice; raised once per account, window, period and level. */
export interface LimitNoticeView {
  kind: LimitKind;
  provider: ProviderId;
  /** The account number, only when the provider has several. */
  account: number | null;
  periodMinutes: number;
  /** The used share in hundredths of a percent, 0 to 10 000. */
  used: number;
  resetsAt: Millis | null;
}

export interface UsageView {
  revision: Revision;
  /** Whether the user wants to be told when a limit runs low. */
  notices: boolean;
  providers: ProviderUsageView[];
}

export interface ProviderUsageView {
  provider: ProviderId;
  /** The most recently read account first. */
  accounts: AccountUsageView[];
  /** Why there are no current limits; may stand next to older values. */
  gap: UsageGap | null;
}

export type UsageGap =
  | 'waiting'
  | 'waitingTerminal'
  | 'notConnected'
  | 'notApproved'
  | 'notInstalled'
  | 'noPlan'
  | 'failed';

/** An account has a number only, never a name or an address. */
export interface AccountUsageView {
  number: number;
  readAt: Millis;
  /** Shortest window first, only those the provider reported. */
  windows: UsageWindowView[];
}

export interface UsageWindowView {
  periodMinutes: number;
  /** The used share in hundredths of a percent, 0 to 10 000. */
  used: number;
  resetsAt: Millis | null;
  readAt: Millis;
}
