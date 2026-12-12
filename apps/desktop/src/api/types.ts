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
  | { kind: 'readyToReview' };

export type Lifecycle = 'observed' | 'ended';
export type Freshness = 'lastKnown' | 'liveVerified';
export type ActivityCategory =
  'fileRead' | 'fileEdit' | 'commandExecution' | 'search' | 'toolActivity' | 'other';

export interface ActivityView {
  category: ActivityCategory;
  toolName: string | null;
  at: Millis;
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
  | 'codexRequestUserInput';
export type TrustValidity = 'valid' | 'needsReapproval' | 'unreadable';
export type ConnectionHealth =
  | 'notChecked'
  | 'checking'
  | 'configured'
  | 'verified'
  | 'needsRepair'
  | 'unknown'
  | 'disconnected';

export interface TrustRecordView {
  provider: ProviderId;
  configurationId: string;
  scope: Scope | null;
  surface: Surface | null;
  directory: string;
  approvedAt: Millis;
  contractVersion: number;
  validity: TrustValidity;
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
  health: ConnectionHealth;
  providerReviewMayBeRequired: boolean;
  capabilities: CapabilityOption[];
  trusted: boolean;
}

export interface TrustView {
  contractVersion: number;
  records: TrustRecordView[];
  candidates: TrustCandidateView[];
  loadFailed: boolean;
}

export interface TrustApproval {
  provider: ProviderId;
  configurationId: string;
  surface: Surface;
  capabilities: Capability[];
}

// Errors (crates/klauvie-app/src/error.rs). They never carry paths or payloads.

export type InputField = 'receipt' | 'session' | 'configuration';
export type FolderProblem =
  'noWorkspace' | 'invalid' | 'networkLocation' | 'notFound' | 'openFailed' | 'unsupported';
export type TrustProblem =
  | 'notApproved'
  | 'healthNotVerified'
  | 'capabilityNotAllowed'
  | 'unsupportedDirectory'
  | 'configurationNotFound';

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
  | { kind: 'trust'; reason: TrustProblem }
  | { kind: 'storage' }
  | { kind: 'internal' };
