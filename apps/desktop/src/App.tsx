import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { api, errorMessage, toAppError } from './api/client';
import type { DashboardView, SessionRef } from './api/types';
import { useDashboard } from './api/useDashboard';
import { Dashboard } from './components/dashboard/Dashboard';
import { SessionDrawer } from './components/dashboard/SessionDrawer';
import type { DrawerFocus, OpenSession, Segment } from './components/dashboard/types';
import { Integrations } from './components/integrations/Integrations';
import { declaredSurface, useTrust } from './components/integrations/useTrust';
import { Header } from './components/shell/Header';
import { chipFor, isStartupFailure, stripItems, type StripItem } from './components/shell/health';
import { Sidebar, type ShellView } from './components/shell/Sidebar';
import { StartupFailed } from './components/shell/StartupFailed';
import { SystemStrip } from './components/shell/SystemStrip';
import { DrawerLayout, SkeletonList, ToastProvider, useToast } from './components/ui';
import { providerTotals, sessionIndex, sessionKey, waitingTotal } from './lib/sessions';
import { useNow } from './lib/time';
import { NARROW_QUERY, useMediaQuery } from './lib/useMediaQuery';

interface Selection {
  ref: SessionRef;
  focus: DrawerFocus;
  /** Grows on every open, so opening the same session again re-applies `focus`. */
  count: number;
}

const LOAD_FAILED: StripItem = {
  id: 'load',
  tone: 'error',
  title: 'Panel verileri alınamadı.',
  body: 'Ajanların bundan etkilenmez. Yeniden deneyebilirsin.',
  actions: ['retry'],
};

const STALE_VIEW: StripItem = {
  id: 'stale',
  tone: 'warning',
  title: 'Panel güncellenemedi.',
  body: 'Son alınan görünüm gösteriliyor.',
  actions: ['retry'],
};

/** The runtime itself needs a retry, not only a fresh read. */
function runtimeNeedsRetry(view: DashboardView | null): boolean {
  if (!view) return false;
  const { health } = view;
  return (
    health.startupFailed ||
    health.ipc.kind === 'unavailable' ||
    health.storage === 'manualRetryRequired'
  );
}

/** Announces only an increase of waiting sessions, politely, without moving focus. */
function useWaitingAnnouncement(waiting: number | null): string {
  const previous = useRef<number | null>(null);
  const [message, setMessage] = useState('');
  useEffect(() => {
    if (waiting === null) return;
    if (previous.current !== null && waiting > previous.current) {
      setMessage(`${waiting} oturum seni bekliyor.`);
    }
    previous.current = waiting;
  }, [waiting]);
  return message;
}

function Shell() {
  const { view, error, refresh, selectProvider, showMore } = useDashboard();
  const trust = useTrust();
  const { show } = useToast();
  const now = useNow();
  const compact = useMediaQuery(NARROW_QUERY);
  const [screen, setScreen] = useState<ShellView>('sessions');
  const [segment, setSegment] = useState<Segment>('all');
  const [selection, setSelection] = useState<Selection | null>(null);
  // The pending count the user acknowledged; a different count asks again.
  const [acknowledgedCount, setAcknowledgedCount] = useState<number | null>(null);
  const [retrying, setRetrying] = useState(false);

  const starting = view === null || view.health.phase === 'starting';
  const waiting = view && !starting ? waitingTotal(view.sessionCounts) : null;
  const announcement = useWaitingAnnouncement(waiting);
  const surfaceOf = useMemo(() => declaredSurface(trust.trust), [trust.trust]);
  const sessions = useMemo(() => (view ? sessionIndex(view) : null), [view]);

  const pendingCount = view?.pendingSummary?.count ?? 0;
  const pendingAcknowledged = pendingCount > 0 && acknowledgedCount === pendingCount;

  const open = useCallback<OpenSession>((ref, focus = 'title') => {
    setSelection((current) => ({
      ref: { provider: ref.provider, sessionId: ref.sessionId },
      focus,
      count: (current?.count ?? 0) + 1,
    }));
  }, []);
  const close = useCallback(() => setSelection(null), []);
  const onChanged = useCallback(() => void refresh(), [refresh]);

  const retry = async () => {
    setRetrying(true);
    try {
      if (runtimeNeedsRetry(view)) await api.retryRuntime();
    } catch (thrown) {
      show(errorMessage(toAppError(thrown)));
    } finally {
      setRetrying(false);
    }
    await refresh();
  };

  const acknowledge = async () => {
    setAcknowledgedCount(pendingCount);
    try {
      await api.acknowledgePendingSummary();
    } catch (thrown) {
      setAcknowledgedCount(null);
      show(errorMessage(toAppError(thrown)));
    }
  };

  const navigate = (next: ShellView) => {
    setScreen(next);
    if (next !== 'sessions') setSelection(null);
    if (next === 'integrations') void trust.reload();
  };

  const strip: StripItem[] = view ? stripItems(view, pendingAcknowledged) : [];
  if (error) strip.unshift(view ? STALE_VIEW : LOAD_FAILED);

  const content = () => {
    if (screen === 'integrations') return <Integrations state={trust} />;
    if (view && isStartupFailure(view)) {
      return (
        <StartupFailed
          onRetry={() => void retry()}
          busy={retrying}
          detail={`phase=${view.health.phase} · startupFailed`}
        />
      );
    }
    if (starting) return error ? null : <SkeletonList count={4} label="Oturumlar yükleniyor" />;
    return (
      <Dashboard
        view={view}
        now={now}
        segment={segment}
        onSegment={setSegment}
        selectedKey={selection ? sessionKey(selection.ref) : null}
        onOpen={open}
        onShowMore={(section) => void showMore(section)}
        onClearFilter={() => {
          setSegment('all');
          void selectProvider('all');
        }}
        onIntegrations={() => navigate('integrations')}
      />
    );
  };

  const drawer =
    screen === 'sessions' && selection && view ? (
      <SessionDrawer
        target={selection.ref}
        focus={selection.focus}
        openCount={selection.count}
        fallback={sessions?.get(sessionKey(selection.ref))}
        revision={view.revision}
        now={now}
        surfaceOf={surfaceOf}
        onClose={close}
        onChanged={onChanged}
      />
    ) : null;

  const showPicker = screen === 'sessions' && view !== null && !starting;

  return (
    <div className="app">
      <Sidebar view={screen} onNavigate={navigate} waiting={waiting} compact={compact} />
      <main className="main">
        <Header
          title={screen === 'sessions' ? 'Oturumlar' : 'Entegrasyonlar'}
          chip={view ? chipFor(view.health) : null}
          compact={compact}
          provider={
            showPicker
              ? {
                  value: view.provider,
                  totals: providerTotals(view.sessionCounts),
                  onChange: (provider) => void selectProvider(provider),
                }
              : undefined
          }
        />
        <DrawerLayout drawer={drawer}>
          <div className="scroller">
            <div className="col">
              {strip.length > 0 && (
                <SystemStrip
                  items={strip}
                  busy={retrying}
                  onAction={(action) => {
                    if (action === 'retry') void retry();
                    else if (action === 'integrations') navigate('integrations');
                    else void acknowledge();
                  }}
                />
              )}
              {content()}
            </div>
          </div>
        </DrawerLayout>
        <p className="sr-only" role="status" aria-live="polite">
          {announcement}
        </p>
      </main>
    </div>
  );
}

/** Production shell (D.4 §21): sidebar, header, system strip, Dashboard and detail panel. */
export function App() {
  return (
    <ToastProvider>
      <Shell />
    </ToastProvider>
  );
}
