// Typed wrappers around the Tauri commands in apps/desktop/src-tauri/src/commands.rs.
// The UI never sends a path: sessions and configurations are identified by their ids only.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type { I18n, Locale } from '../i18n';
import type {
  AppError,
  AppInfo,
  CenterQuery,
  CenterView,
  ChangeOutcome,
  ConfigurationRef,
  DashboardView,
  EditorId,
  EnvironmentView,
  ForgetTarget,
  HealthView,
  InstallView,
  LimitNoticeView,
  MutationOutcome,
  NotificationChange,
  NotificationList,
  OnboardingChange,
  OnboardingView,
  PopupId,
  PopupView,
  ProjectPage,
  ProviderFilter,
  Receipt,
  Retention,
  SectionKind,
  SessionNotificationsView,
  SessionRef,
  SetupKind,
  SetupPlanView,
  TrustApproval,
  TrustView,
  UpdateView,
  UsageView,
} from './types';

/** Emitted by the backend after a stored change; the payload is the new revision. */
export const CHANGED_EVENT = 'dashboard://changed';
/** Sent to the popup window with its complete state (`PopupView`). */
/** Sent to the main window while a newer version is downloaded and installed. */
export const INSTALL_EVENT = 'update://changed';
export const POPUP_UPDATE_EVENT = 'popup://update';
/** Sent to the main window when the user opens a popup; the payload is the popup's id. */
export const POPUP_OPEN_EVENT = 'popup://open';
/**
 * Sent to the popup window just before it closes, so Vie can leave; the window closes on its own
 * shortly after (KL-014G). It carries no payload.
 */
export const POPUP_CLOSING_EVENT = 'popup://closing';
/**
 * Sent to the main window, while it is open, for a notice that would otherwise be a desktop popup.
 * A notice goes to exactly one of the two.
 */
export const LIVE_NOTICE_EVENT = 'notice://live';

/** A record, so the compiler asks for every kind: one left out would be shown as `internal`. */
const ERROR_KINDS: Record<AppError['kind'], true> = {
  busy: true,
  timeout: true,
  shuttingDown: true,
  alreadyRunning: true,
  runtimeUnavailable: true,
  invalidInput: true,
  notFound: true,
  rateLimited: true,
  folder: true,
  session: true,
  trust: true,
  setup: true,
  bridge: true,
  update: true,
  pageNotOpened: true,
  onboardingMoved: true,
  storage: true,
  internal: true,
};

export function isAppError(value: unknown): value is AppError {
  return (
    typeof value === 'object' &&
    value !== null &&
    'kind' in value &&
    typeof value.kind === 'string' &&
    Object.hasOwn(ERROR_KINDS, value.kind)
  );
}

/** A rejected command. `error` is the backend's typed error, or `internal` for anything else. */
export class CommandError extends Error {
  readonly error: AppError;

  constructor(error: AppError) {
    super(error.kind);
    this.name = 'CommandError';
    this.error = error;
  }
}

/** The typed error behind any thrown value. */
export function toAppError(value: unknown): AppError {
  if (value instanceof CommandError) return value.error;
  if (isAppError(value)) return value;
  return { kind: 'internal' };
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw new CommandError(toAppError(error));
  }
}

export const api = {
  dashboard: () => call<DashboardView>('dashboard'),
  selectProvider: (provider: ProviderFilter) =>
    call<DashboardView>('select_provider', { provider }),
  showMoreSessions: (section: SectionKind) =>
    call<DashboardView>('show_more_sessions', { section }),
  sessionNotifications: (session: SessionRef) =>
    call<SessionNotificationsView>('session_notifications', { session }),
  showMoreNotifications: (session: SessionRef, list: NotificationList) =>
    call<SessionNotificationsView>('show_more_notifications', { session, list }),
  /** The notification centre: one filtered, windowed read of the whole history. */
  notificationCenter: (query: CenterQuery) => call<CenterView>('notification_center', { query }),
  /** Mark read or unread, dismiss or delete. Never touches sessions or agent state. */
  changeNotifications: (change: NotificationChange) =>
    call<ChangeOutcome>('change_notifications', { change }),
  health: () => call<HealthView>('health'),
  dismiss: (receipt: Receipt) => call<MutationOutcome>('dismiss', { receipt }),
  /** The user's own name for a session; null or blank text removes it. Checked in Rust. */
  renameSession: (session: SessionRef, name: string | null) =>
    call<MutationOutcome>('rename_session', { session, name }),
  /** Takes a session off the dashboard without deleting it; its next event brings it back. */
  hideSession: (session: SessionRef) => call<MutationOutcome>('hide_session', { session }),
  /**
   * Permanently deletes finished sessions and their notifications. Sessions open now are kept, so
   * `affected` can be lower than asked.
   */
  forgetSessions: (target: ForgetTarget) => call<ChangeOutcome>('forget_sessions', { target }),
  /** How long finished history is kept. */
  retention: () => call<Retention>('retention'),
  /** A shorter period also removes routine backups that hold older history. */
  setRetention: (retention: Retention) => call<null>('set_retention', { retention }),
  /** How far the first setup is. */
  onboarding: () => call<OnboardingView>('onboarding'),
  /** One step of the first setup; fails with `onboardingMoved` when it no longer fits. */
  changeOnboarding: (change: OnboardingChange) =>
    call<OnboardingView>('change_onboarding', { change }),
  /** Looks once at what is installed. Ask when a screen needs it, never on a timer. */
  environment: () => call<EnvironmentView>('environment'),
  /** The version, channel and licence of this copy. */
  appInfo: () => call<AppInfo>('app_info'),
  /** Asks GitHub for the published versions; downloads none of them. */
  checkForUpdates: () => call<UpdateView>('check_for_updates'),
  /** How far an installation is; `onInstallChanged` tells about changes. */
  updateInstall: () => call<InstallView>('update_install'),
  /** Downloads the version the last check found and checks its signature. Installs nothing. */
  downloadUpdate: () => call<null>('download_update'),
  /** Stops the download, or throws the finished one away. */
  cancelUpdate: () => call<null>('cancel_update'),
  /** Closes Klauvie, installs the downloaded version and opens it: ask the user first. */
  installUpdate: () => call<null>('install_update'),
  /** Opens one of Klauvie's own pages in the browser. */
  openProjectPage: (page: ProjectPage) => call<null>('open_project_page', { page }),
  /** The licences of the packages in Klauvie. Long: ask only when the user opens them. */
  thirdPartyNotices: () => call<string>('third_party_notices'),
  /** The plan limits the providers reported. Reads what is stored; asks no provider. */
  usageLimits: () => call<UsageView>('usage_limits'),
  /** Turns the notices about plan limits on or off. The limits themselves stay visible. */
  setUsageNotices: (enabled: boolean) => call<null>('set_usage_notices', { enabled }),
  /** Lets Klauvie ask the user's Claude account for its plan limits, or stops it. */
  setClaudeLimits: (enabled: boolean) => call<TrustView>('set_claude_limits', { enabled }),
  acknowledgePendingSummary: () => call<null>('acknowledge_pending_summary'),
  retryRuntime: () => call<null>('retry_runtime'),
  openWorkspaceFolder: (session: SessionRef) => call<null>('open_workspace_folder', { session }),
  /** Shows the session's own conversation in its VS Code window, or fails and opens nothing. */
  openSession: (session: SessionRef) => call<null>('open_session', { session }),
  panelTrust: () => call<TrustView>('panel_trust'),
  checkPanelTrust: (configuration: ConfigurationRef) =>
    call<TrustView>('check_panel_trust', { configuration }),
  approvePanelTrust: (approval: TrustApproval) =>
    call<TrustView>('approve_panel_trust', { approval }),
  revokePanelTrust: (configuration: ConfigurationRef) =>
    call<TrustView>('revoke_panel_trust', { configuration }),
  /** What a change to a provider's settings file would do. Writes nothing. */
  planProviderSetup: (configuration: ConfigurationRef, kind: SetupKind) =>
    call<SetupPlanView>('plan_provider_setup', { configuration, kind }),
  /** Applies exactly the plan the user confirmed, then checks the connection again. */
  applyProviderSetup: (planId: number) => call<TrustView>('apply_provider_setup', { planId }),
  /** Lets these VS Codes add Klauvie's own extension. Nothing is downloaded. */
  installBridge: (editors: EditorId[]) => call<null>('install_bridge', { editors }),
  /** Whether an open VS Code window with the extension answers right now. */
  bridgeConnected: () => call<boolean>('bridge_connected'),
  /** Tells the tray which language its menu uses. Only the two supported tags are accepted. */
  setTrayLanguage: (language: Locale) => call<null>('set_tray_language', { language }),
  /** The popup showing now, or null. Only the popup window may call the popup commands. */
  popupCurrent: () => call<PopupView | null>('popup_current'),
  /** Closes the popup and brings what it is about forward in the main window. Marks nothing. */
  popupOpen: (id: PopupId) => call<null>('popup_open', { id }),
  /**
   * Shows the conversation the popup is about in its VS Code window, without the main window. Then
   * the notification is read and the popup closes; when it fails, nothing is opened or marked.
   */
  popupGo: (id: PopupId) => call<null>('popup_go', { id }),
  /** Closes the popup. The notification stays unread. */
  popupClose: (id: PopupId) => call<null>('popup_close', { id }),
  /** The pointer is over the popup (held) or has left it: its timer pauses or restarts. */
  popupHold: (id: PopupId, held: boolean) => call<null>('popup_hold', { id, held }),
  /**
   * Vie has arrived next to the popup (or is flying in): only the window's shape follows, so its
   * empty transparent area lets clicks through. Changes no popup state.
   */
  popupSettled: (settled: boolean) => call<null>('popup_settled', { settled }),
};

const POPUP_ID_PATTERN = /^(?:limit-)?[1-9]\d{0,18}$/;
/** An id that stands for a limit notice, not for a stored notification. */
export const isLimitPopup = (id: PopupId): boolean => id.startsWith('limit-');
const POPUP_KINDS: readonly string[] = [
  'question',
  'permission',
  'otherAttention',
  'readyToReview',
];
const LIMIT_KINDS: readonly string[] = ['limitWarning', 'limitReached', 'limitRenewed'];

const isCount = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;

/** A limit notice from the backend; anything that does not fit the contract is not shown. */
export function isLimitNotice(value: unknown): value is LimitNoticeView {
  if (typeof value !== 'object' || value === null) return false;
  const notice = value as Record<string, unknown>;
  return (
    typeof notice.kind === 'string' &&
    LIMIT_KINDS.includes(notice.kind) &&
    (notice.provider === 'claude' || notice.provider === 'codex') &&
    (notice.account === null || isCount(notice.account)) &&
    isCount(notice.periodMinutes) &&
    notice.periodMinutes > 0 &&
    isCount(notice.used) &&
    notice.used <= 10_000 &&
    (notice.resetsAt === null || isCount(notice.resetsAt))
  );
}

/** A limit popup carries its limit (of the same kind); a notification carries none. */
function subjectFits(view: Record<string, unknown>): boolean {
  if (typeof view.kind !== 'string' || typeof view.id !== 'string') return false;
  if (!isLimitPopup(view.id)) return POPUP_KINDS.includes(view.kind) && view.limit === null;
  return (
    isLimitNotice(view.limit) &&
    view.limit.kind === view.kind &&
    view.limit.provider === view.provider
  );
}

/** A popup payload from the backend; anything that does not fit the contract is not shown. */
export function isPopupView(value: unknown): value is PopupView {
  if (typeof value !== 'object' || value === null) return false;
  const view = value as Record<string, unknown>;
  return (
    typeof view.id === 'string' &&
    POPUP_ID_PATTERN.test(view.id) &&
    (view.priority === 'p1' || view.priority === 'p2') &&
    subjectFits(view) &&
    (view.provider === 'claude' || view.provider === 'codex') &&
    (view.project === null || typeof view.project === 'string') &&
    isCount(view.more)
  );
}

/** Subscribes to the popup window's state. Invalid payloads are ignored. */
export function onPopupUpdate(handler: (view: PopupView) => void): Promise<UnlistenFn> {
  return listen<unknown>(POPUP_UPDATE_EVENT, (event) => {
    if (isPopupView(event.payload)) handler(event.payload);
  });
}

/** Subscribes to "the user opened this popup". Anything but a popup id is ignored. */
export function onPopupOpen(handler: (id: PopupId) => void): Promise<UnlistenFn> {
  return listen<unknown>(POPUP_OPEN_EVENT, (event) => {
    if (typeof event.payload === 'string' && POPUP_ID_PATTERN.test(event.payload)) {
      handler(event.payload);
    }
  });
}

/** Subscribes to the notices the open main window announces. Invalid payloads are ignored. */
export function onLiveNotice(handler: (notice: PopupView) => void): Promise<UnlistenFn> {
  return listen<unknown>(LIVE_NOTICE_EVENT, (event) => {
    if (isPopupView(event.payload)) handler(event.payload);
  });
}

/** Subscribes to "this popup window is about to close". */
export function onPopupClosing(handler: () => void): Promise<UnlistenFn> {
  return listen<unknown>(POPUP_CLOSING_EVENT, () => handler());
}

const INSTALL_KINDS: readonly string[] = [
  'idle',
  'downloading',
  'ready',
  'installing',
  'failed',
] satisfies InstallView['kind'][];

function isInstallView(value: unknown): value is InstallView {
  if (typeof value !== 'object' || value === null || !('kind' in value)) return false;
  return typeof value.kind === 'string' && INSTALL_KINDS.includes(value.kind);
}

/** Subscribes to the progress of an installation. */
export function onInstallChanged(handler: (view: InstallView) => void): Promise<UnlistenFn> {
  return listen<unknown>(INSTALL_EVENT, (event) => {
    if (isInstallView(event.payload)) handler(event.payload);
  });
}

/** Subscribes to stored changes. The payload is validated: anything else is ignored. */
export function onDashboardChanged(handler: (revision: string) => void): Promise<UnlistenFn> {
  return listen<unknown>(CHANGED_EVENT, (event) => {
    const revision = typeof event.payload === 'number' ? String(event.payload) : event.payload;
    if (typeof revision === 'string' && /^\d{1,20}$/.test(revision)) handler(revision);
  });
}

/** Message for an error in the selected language. No paths, no exclamation marks, always a next step. */
export function errorMessage(i18n: I18n, error: AppError): string {
  switch (error.kind) {
    case 'folder':
      return i18n.t(`error.folder.${error.reason}`);
    case 'session':
      return i18n.t(`error.session.${error.reason}`);
    case 'trust':
      return i18n.t(`error.trust.${error.reason}`);
    case 'setup':
      return i18n.t(`error.setup.${error.reason}`);
    case 'bridge':
      return i18n.t(`error.bridge.${error.reason}`);
    case 'update':
      return i18n.t(`error.update.${error.reason}`);
    case 'invalidInput':
      return i18n.t(error.field === 'name' ? 'error.invalidName' : 'error.invalidInput');
    default:
      return i18n.t(`error.${error.kind}`);
  }
}
