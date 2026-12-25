// Health → header chip and system strip (DASHBOARD §9). Pure functions: the components only draw.
import type { DashboardView, HealthView } from '../../api/types';
import type { Translate } from '../../i18n';
import { unreadTotal } from '../../lib/center';
import { sectionTotal } from '../../lib/sessions';

export type HealthTone = 'secondary' | 'error' | 'warning' | 'active';

export interface Chip {
  label: string;
  tone: HealthTone;
}

/** The chip names Klauvie's monitoring state in one word, in the §9.1 priority order. */
export function chipFor(t: Translate, health: HealthView): Chip {
  if (health.phase === 'starting') return { label: t('chip.starting'), tone: 'secondary' };
  if (health.phase === 'shuttingDown') return { label: t('chip.shuttingDown'), tone: 'secondary' };
  if (health.phase === 'stopped' || health.startupFailed) {
    return { label: t('chip.notMonitoring'), tone: 'error' };
  }
  if (health.storage === 'manualRetryRequired') {
    return { label: t('chip.recordingStopped'), tone: 'error' };
  }
  if (health.ipc.kind === 'unavailable') return { label: t('chip.noEvents'), tone: 'error' };
  if (health.ipc.kind === 'retrying' || health.ipc.kind === 'disconnected') {
    return { label: t('chip.reconnecting'), tone: 'warning' };
  }
  if (health.storage === 'busy') return { label: t('chip.delayed'), tone: 'warning' };
  if (health.phase === 'degraded') return { label: t('chip.limited'), tone: 'warning' };
  // Never green: monitoring is not a success claim.
  return { label: t('chip.monitoring'), tone: 'active' };
}

export type StripAction = 'retry' | 'integrations' | 'acknowledge' | 'showUpdate' | 'hideUpdate';

export interface StripItem {
  id: string;
  tone: Exclude<HealthTone, 'active'>;
  title: string;
  body?: string;
  actions: StripAction[];
  /** Technical kind, shown only under [Details] (§9.3). Never translated. */
  detail?: string;
}

/** Startup failed and there is nothing to show: the whole page explains it (§9.2, row 1). */
export function isStartupFailure(view: DashboardView): boolean {
  return view.health.startupFailed && sectionTotal(view) === 0;
}

export function startupFailure(t: Translate): { title: string; body: string } {
  return { title: t('strip.startupFailed.title'), body: t('strip.startupFailed.body') };
}

/**
 * Strip items, most important first (§9.2). Only the first is drawn; the rest sit behind "+N".
 * `NeedsRepair` and [Open notifications] wait for their screens.
 */
export function stripItems(
  t: Translate,
  view: DashboardView,
  pendingAcknowledged = false,
): StripItem[] {
  const { health } = view;
  const items: StripItem[] = [];
  if (health.startupFailed && !isStartupFailure(view)) {
    items.push({
      id: 'startup',
      tone: 'error',
      title: t('strip.startupFailed.title'),
      body: t('strip.startupFailed.body'),
      actions: ['retry'],
      detail: `phase=${health.phase} · startupFailed`,
    });
  }
  if (health.ipc.kind === 'unavailable') {
    items.push({
      id: 'ipc-unavailable',
      tone: 'error',
      title: t('strip.ipcUnavailable.title'),
      body: t('strip.ipcUnavailable.body'),
      actions: ['retry'],
    });
  }
  if (health.storage === 'manualRetryRequired') {
    items.push({
      id: 'storage',
      tone: 'error',
      title: t('strip.storage.title'),
      body: t('strip.storage.body'),
      actions: ['retry'],
      detail: 'storage=ManualRetryRequired',
    });
  }
  if (health.ipc.kind === 'retrying') {
    items.push({
      id: 'ipc-retrying',
      tone: 'warning',
      title: t('strip.ipcRetrying.title'),
      body: t('strip.ipcRetrying.body', { attempt: health.ipc.attempt }),
      actions: [],
    });
  } else if (health.ipc.kind === 'disconnected') {
    items.push({
      id: 'ipc-disconnected',
      tone: 'warning',
      title: t('strip.ipcDisconnected.title'),
      body: t('strip.ipcDisconnected.body'),
      actions: [],
    });
  }
  if (health.trustLoadFailed) {
    items.push({
      id: 'trust',
      tone: 'warning',
      title: t('strip.trust.title'),
      body: t('strip.trust.body'),
      actions: ['integrations'],
    });
  }
  // KL-014G.1 §11: the summary is taken once at startup and counted every notification that was
  // not dismissed, read ones too, so its number drifted from the bell's. It still decides whether
  // the line shows (once per run), but the number is the bell's: unread and not dismissed, from
  // the same view. When nothing is unread any more the line has nothing to say and stays hidden.
  const pending = view.pendingSummary ? unreadTotal(view.notificationCounts) : 0;
  if (pending > 0 && !pendingAcknowledged) {
    items.push({
      id: 'pending',
      tone: 'secondary',
      title: t('strip.pending.title', { count: pending }),
      actions: ['acknowledge'],
    });
  }
  return items;
}
