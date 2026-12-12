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
  HealthView,
  MutationOutcome,
  NotificationChange,
  NotificationList,
  ProviderFilter,
  Receipt,
  SectionKind,
  SessionNotificationsView,
  SessionRef,
  TrustApproval,
  TrustView,
} from './types';

/** Emitted by the backend after a stored change; the payload is the new revision. */
export const CHANGED_EVENT = 'dashboard://changed';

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
  /** Tells the tray which language its menu uses. Only the two supported tags are accepted. */
  setTrayLanguage: (language: Locale) => call<null>('set_tray_language', { language }),
};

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
    default:
      return i18n.t(`error.${error.kind}`);
  }
}
