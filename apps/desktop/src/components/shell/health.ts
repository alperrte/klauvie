// Health → header chip and system strip (DASHBOARD §9). Pure functions: the components only draw.
import type { DashboardView, HealthView } from '../../api/types';
import { sectionTotal } from '../../lib/sessions';

export type HealthTone = 'secondary' | 'error' | 'warning' | 'active';

export interface Chip {
  label: string;
  tone: HealthTone;
}

/** The chip names Klauvie's monitoring state in one word, in the §9.1 priority order. */
export function chipFor(health: HealthView): Chip {
  if (health.phase === 'starting') return { label: 'Başlatılıyor…', tone: 'secondary' };
  if (health.phase === 'shuttingDown') return { label: 'Kapanıyor…', tone: 'secondary' };
  if (health.phase === 'stopped' || health.startupFailed) {
    return { label: 'İzlenmiyor', tone: 'error' };
  }
  if (health.storage === 'manualRetryRequired') return { label: 'Kayıt durdu', tone: 'error' };
  if (health.ipc.kind === 'unavailable') return { label: 'Olay alınamıyor', tone: 'error' };
  if (health.ipc.kind === 'retrying' || health.ipc.kind === 'disconnected') {
    return { label: 'Yeniden bağlanıyor', tone: 'warning' };
  }
  if (health.storage === 'busy') return { label: 'Gecikmeli', tone: 'warning' };
  if (health.phase === 'degraded') return { label: 'Kısıtlı izleme', tone: 'warning' };
  // Never green: monitoring is not a success claim.
  return { label: 'İzleniyor', tone: 'active' };
}

export type StripAction = 'retry' | 'integrations' | 'acknowledge';

export interface StripItem {
  id: string;
  tone: Exclude<HealthTone, 'active'>;
  title: string;
  body?: string;
  actions: StripAction[];
  /** Technical kind, shown only under [Ayrıntılar] (§9.3). */
  detail?: string;
}

const STARTUP_TITLE = 'Klauvie başlatılamadı.';
const STARTUP_BODY =
  'Yerel veriler açılamadı. Ajanların bundan etkilenmez; yalnızca Klauvie onları şu an izleyemiyor.';

/** Startup failed and there is nothing to show: the whole page explains it (§9.2, row 1). */
export function isStartupFailure(view: DashboardView): boolean {
  return view.health.startupFailed && sectionTotal(view) === 0;
}

export const STARTUP_FAILURE = { title: STARTUP_TITLE, body: STARTUP_BODY } as const;

/**
 * Strip items, most important first (§9.2). Only the first is drawn; the rest sit behind "+N".
 * `NeedsRepair` and [Bildirimleri aç] wait for their screens.
 */
export function stripItems(view: DashboardView, pendingAcknowledged = false): StripItem[] {
  const { health } = view;
  const items: StripItem[] = [];
  if (health.startupFailed && !isStartupFailure(view)) {
    items.push({
      id: 'startup',
      tone: 'error',
      title: STARTUP_TITLE,
      body: STARTUP_BODY,
      actions: ['retry'],
      detail: `phase=${health.phase} · startupFailed`,
    });
  }
  if (health.ipc.kind === 'unavailable') {
    items.push({
      id: 'ipc-unavailable',
      tone: 'error',
      title: 'Olay alıcısı başlatılamadı.',
      body: 'Bu çalıştırmada ajan olayları alınamıyor. Aşağıdakiler son bilinen durumlardır.',
      actions: ['retry'],
    });
  }
  if (health.storage === 'manualRetryRequired') {
    items.push({
      id: 'storage',
      tone: 'error',
      title: 'Yeni olaylar kaydedilemiyor.',
      body: 'Ajanların çalışmaya devam ediyor; Klauvie yalnızca kayıt tutamıyor.',
      actions: ['retry'],
      detail: 'storage=ManualRetryRequired',
    });
  }
  if (health.ipc.kind === 'retrying') {
    items.push({
      id: 'ipc-retrying',
      tone: 'warning',
      title: 'Ajan olayları alınamıyor.',
      body: `Yeniden bağlanılıyor (deneme ${health.ipc.attempt})…`,
      actions: [],
    });
  } else if (health.ipc.kind === 'disconnected') {
    items.push({
      id: 'ipc-disconnected',
      tone: 'warning',
      title: 'Ajan olayları alınamıyor.',
      body: 'Olay alıcısı bağlı değil.',
      actions: [],
    });
  }
  if (health.trustLoadFailed) {
    items.push({
      id: 'trust',
      tone: 'warning',
      title: 'Bağlantı onayları okunamadı.',
      body: 'Bu çalıştırmada onaylı bağlantı yokmuş gibi davranılıyor. Ajanların bundan etkilenmez.',
      actions: ['integrations'],
    });
  }
  const pending = view.pendingSummary?.count ?? 0;
  if (pending > 0 && !pendingAcknowledged) {
    items.push({
      id: 'pending',
      tone: 'secondary',
      title: `${pending} bekleyen bildirimin var.`,
      actions: ['acknowledge'],
    });
  }
  return items;
}
