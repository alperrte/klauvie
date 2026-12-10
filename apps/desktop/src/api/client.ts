// Typed wrappers around the Tauri commands in apps/desktop/src-tauri/src/commands.rs.
// The UI never sends a path: sessions and configurations are identified by their ids only.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type {
  AppError,
  ConfigurationRef,
  DashboardView,
  HealthView,
  MutationOutcome,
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
};

/** Subscribes to stored changes. The payload is validated: anything else is ignored. */
export function onDashboardChanged(handler: (revision: string) => void): Promise<UnlistenFn> {
  return listen<unknown>(CHANGED_EVENT, (event) => {
    const revision = typeof event.payload === 'number' ? String(event.payload) : event.payload;
    if (typeof revision === 'string' && /^\d{1,20}$/.test(revision)) handler(revision);
  });
}

/** Turkish message for an error. No paths, no exclamation marks, always a next step. */
export function errorMessage(error: AppError): string {
  switch (error.kind) {
    case 'busy':
      return 'Klauvie şu an meşgul. Biraz sonra yeniden dene.';
    case 'timeout':
      return 'Yanıt zamanında gelmedi. Yeniden dene.';
    case 'shuttingDown':
      return 'Klauvie kapanıyor.';
    case 'alreadyRunning':
      return 'Klauvie başka bir pencerede zaten açık.';
    case 'runtimeUnavailable':
      return 'İzleme şu an durdu. Yeniden denemeyi seç.';
    case 'invalidInput':
      return 'Bu öğe artık geçerli değil. Liste yenilendi.';
    case 'notFound':
      return 'Bu öğe artık listede değil. Liste yenilendi.';
    case 'rateLimited':
      return 'Biraz bekleyip yeniden dene.';
    case 'storage':
      return 'Yerel kayıt okunamadı ya da yazılamadı.';
    case 'internal':
      return "Klauvie'de beklenmeyen bir hata oldu. Yeniden dene.";
    case 'folder':
      return FOLDER_MESSAGE[error.reason];
    case 'trust':
      return TRUST_MESSAGE[error.reason];
  }
}

const FOLDER_MESSAGE = {
  noWorkspace: 'Bu oturumun çalışma alanı bilinmiyor.',
  invalid: 'Çalışma alanı geçerli bir yerel klasör değil.',
  networkLocation: 'Ağ konumları güvenlik nedeniyle açılmıyor.',
  notFound: 'Klasör bulunamadı. Taşınmış ya da silinmiş olabilir.',
  openFailed: 'Dosya gezgini başlatılamadı. Yeniden dene.',
  unsupported: 'Bu sistemde klasör açma desteklenmiyor.',
} as const;

const TRUST_MESSAGE = {
  notApproved: 'Onaylamak için yetenekleri seçmen gerekiyor.',
  healthNotVerified: 'Önce bağlantıyı kontrol et. Onay için doğrulanmış bir kontrol gerekiyor.',
  capabilityNotAllowed: 'Seçilen yetenek bu yüzeyde izinli değil.',
  unsupportedDirectory: 'Bu yapılandırma klasörü desteklenmiyor.',
  configurationNotFound: 'Bu yapılandırma artık bu bilgisayarda bulunmuyor.',
} as const;
