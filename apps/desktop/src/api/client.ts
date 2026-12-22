// Typed wrappers around the Tauri commands in apps/desktop/src-tauri/src/commands.rs.
// The UI never sends a path: sessions and configurations are identified by their ids only.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type { I18n, Locale } from '../i18n';
import type {
  AppError,
  CenterQuery,
  CenterView,
  ChangeOutcome,
  ConfigurationRef,
  DashboardView,
  ForgetTarget,
  HealthView,
  MutationOutcome,
  NotificationChange,
  NotificationList,
  PopupView,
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
} from './types';

/** Emitted by the backend after a stored change; the payload is the new revision. */
export const CHANGED_EVENT = 'dashboard://changed';
/** Sent to the popup window with its complete state (`PopupView`). */
export const POPUP_UPDATE_EVENT = 'popup://update';
/** Sent to the main window when the user opens a popup; the payload is the receipt. */
export const POPUP_OPEN_EVENT = 'popup://open';
/**
 * Sent to the popup window just before it closes, so Vie can leave; the window closes on its own
 * shortly after (KL-014G). It carries no payload.
 */
export const POPUP_CLOSING_EVENT = 'popup://closing';

const ERROR_KINDS = new Set<AppError['kind']>([
  'busy',
  'timeout',
  'shuttingDown',
  'alreadyRunning',
  'runtimeUnavailable',
  'invalidInput',
  'notFound',
  'rateLimited',
  'folder',
  'trust',
  'setup',
  'storage',
  'internal',
]);

export function isAppError(value: unknown): value is AppError {
  return (
    typeof value === 'object' &&
    value !== null &&
    'kind' in value &&
    typeof value.kind === 'string' &&
    ERROR_KINDS.has(value.kind as AppError['kind'])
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
  markRead: (receipt: Receipt) => call<MutationOutcome>('mark_read', { receipt }),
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
  acknowledgePendingSummary: () => call<null>('acknowledge_pending_summary'),
  retryRuntime: () => call<null>('retry_runtime'),
  openWorkspaceFolder: (session: SessionRef) => call<null>('open_workspace_folder', { session }),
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
  /** Tells the tray which language its menu uses. Only the two supported tags are accepted. */
  setTrayLanguage: (language: Locale) => call<null>('set_tray_language', { language }),
  /** The popup showing now, or null. Only the popup window may call the popup commands. */
  popupCurrent: () => call<PopupView | null>('popup_current'),
  /** Closes the popup and brings the notification forward in the main window. Marks nothing. */
  popupOpen: (receipt: Receipt) => call<null>('popup_open', { receipt }),
  /** Closes the popup. The notification stays unread. */
  popupClose: (receipt: Receipt) => call<null>('popup_close', { receipt }),
  /** The pointer is over the popup (held) or has left it: its timer pauses or restarts. */
  popupHold: (receipt: Receipt, held: boolean) => call<null>('popup_hold', { receipt, held }),
  /**
   * Vie has arrived next to the popup (or is flying in): only the window's shape follows, so its
   * empty transparent area lets clicks through. Changes no popup state.
   */
  popupSettled: (settled: boolean) => call<null>('popup_settled', { settled }),
};

const RECEIPT_PATTERN = /^[1-9]\d{0,18}$/;
const POPUP_KINDS: readonly string[] = [
  'question',
  'permission',
  'otherAttention',
  'readyToReview',
];

/** A popup payload from the backend; anything that does not fit the contract is not shown. */
export function isPopupView(value: unknown): value is PopupView {
  if (typeof value !== 'object' || value === null) return false;
  const view = value as Record<string, unknown>;
  return (
    typeof view.receipt === 'string' &&
    RECEIPT_PATTERN.test(view.receipt) &&
    (view.priority === 'p1' || view.priority === 'p2') &&
    typeof view.kind === 'string' &&
    POPUP_KINDS.includes(view.kind) &&
    (view.provider === 'claude' || view.provider === 'codex') &&
    (view.project === null || typeof view.project === 'string') &&
    typeof view.more === 'number' &&
    Number.isInteger(view.more) &&
    view.more >= 0
  );
}

/** Subscribes to the popup window's state. Invalid payloads are ignored. */
export function onPopupUpdate(handler: (view: PopupView) => void): Promise<UnlistenFn> {
  return listen<unknown>(POPUP_UPDATE_EVENT, (event) => {
    if (isPopupView(event.payload)) handler(event.payload);
  });
}

/** Subscribes to "the user opened this notification's popup". Anything but a receipt is ignored. */
export function onPopupOpen(handler: (receipt: Receipt) => void): Promise<UnlistenFn> {
  return listen<unknown>(POPUP_OPEN_EVENT, (event) => {
    if (typeof event.payload === 'string' && RECEIPT_PATTERN.test(event.payload)) {
      handler(event.payload);
    }
  });
}

/** Subscribes to "this popup window is about to close". */
export function onPopupClosing(handler: () => void): Promise<UnlistenFn> {
  return listen<unknown>(POPUP_CLOSING_EVENT, () => handler());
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
    case 'trust':
      return i18n.t(`error.trust.${error.reason}`);
    case 'setup':
      return i18n.t(`error.setup.${error.reason}`);
    case 'invalidInput':
      return i18n.t(error.field === 'name' ? 'error.invalidName' : 'error.invalidInput');
    default:
      return i18n.t(`error.${error.kind}`);
  }
}
