import { useCallback, useEffect, useMemo, useRef, useState } from 'react';

import { api, errorMessage, isLimitPopup, onPopupOpen, toAppError } from './api/client';
import type { DashboardView, SectionKind, SessionRef } from './api/types';
import { useDashboard } from './api/useDashboard';
import { useLiveNotice } from './api/useLiveNotice';
import { useUpdates } from './api/useUpdates';
import { useUsage } from './api/useUsage';
import { Dashboard } from './components/dashboard/Dashboard';
import { SessionDrawer } from './components/dashboard/SessionDrawer';
import type { DrawerFocus, OpenSession } from './components/dashboard/types';
import { History } from './components/history/History';
import { Settings } from './components/settings/Settings';
import type { SettingsSection } from './components/settings/sections';
import { Onboarding } from './components/onboarding/Onboarding';
import { Notifications, type FocusRequest } from './components/notifications/Notifications';
import { useTrust } from './components/integrations/useTrust';
import { Header } from './components/shell/Header';
import { NotificationBell } from './components/shell/NotificationBell';
import { chipFor, isStartupFailure, stripItems, type StripItem } from './components/shell/health';
import { Sidebar, type ShellView } from './components/shell/Sidebar';
import { StartupFailed } from './components/shell/StartupFailed';
import { SystemStrip } from './components/shell/SystemStrip';
import {
  Drawer,
  DrawerLayout,
  PROVIDER_NAME,
  SkeletonList,
  ToastProvider,
  useToast,
} from './components/ui';
import { forgetSetupLines } from './vie/setupVoice';
import { useAnnouncements } from './vie/useAnnouncements';
import { VieDemoPanel } from './vie/VieSettingsFields';
import { useI18n, type Locale, type MessageKey, type Translate } from './i18n';
import { unreadTotal } from './lib/center';
import { LIMIT_TITLE, noticeText } from './lib/limits';
import { deskTones } from './lib/paper';
import { PaperTonesContext } from './lib/paperTones';
import { deskNotes, providerTotals, sessionIndex, sessionKey, waitingTotal } from './lib/sessions';
import { useNow } from './lib/time';
import { NARROW_QUERY, useMediaQuery } from './lib/useMediaQuery';

interface Selection {
  ref: SessionRef;
  focus: DrawerFocus;
  /** Grows on every open, so opening the same session again re-applies `focus`. */
  count: number;
}

/** Where the notification panel keeps the width the user chose. */
const CENTER_WIDTH_KEY = 'klauvie.centerWidth';

const NAV_TITLE = {
  sessions: 'nav.sessions',
  history: 'nav.history',
  settings: 'nav.settings',
} as const satisfies Record<ShellView, MessageKey>;

const loadFailed = (t: Translate): StripItem => ({
  id: 'load',
  tone: 'error',
  title: t('strip.load.title'),
  body: t('strip.load.body'),
  actions: ['retry'],
});

const staleView = (t: Translate): StripItem => ({
  id: 'stale',
  tone: 'warning',
  title: t('strip.stale.title'),
  body: t('strip.stale.body'),
  actions: ['retry'],
});

const newVersion = (t: Translate, version: string): StripItem => ({
  id: 'update',
  tone: 'secondary',
  title: t('strip.update.title', { version }),
  actions: ['showUpdate', 'hideUpdate'],
});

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

/**
 * Announces only an increase of waiting sessions, politely, without moving focus. Returns the
 * count to announce (or null), so the sentence is written in the language shown at that moment.
 */
function useWaitingAnnouncement(waiting: number | null): number | null {
  const previous = useRef<number | null>(null);
  const [announced, setAnnounced] = useState<number | null>(null);
  useEffect(() => {
    if (waiting === null) return;
    if (previous.current !== null && waiting > previous.current) setAnnounced(waiting);
    previous.current = waiting;
  }, [waiting]);
  return announced;
}

/** Keeps the system tray menu in the language shown in the window. Cosmetic: failures are ignored. */
function useTrayLanguage(locale: Locale): void {
  useEffect(() => {
    api.setTrayLanguage(locale).catch(() => undefined);
  }, [locale]);
}

/**
 * The user opened a desktop popup: the notification history opens over the Sessions screen and is
 * told which notification to show. The request is kept until the history is on screen, so it also
 * works while the window was hidden, during the first setup or while the dashboard was still
 * starting. A limit popup has no stored notification: it only brings up the Sessions screen,
 * where the limits are.
 */
function usePopupOpen(): FocusRequest | null {
  const [opened, setOpened] = useState<FocusRequest | null>(null);
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    onPopupOpen((id) =>
      setOpened((current) => ({ receipt: id, count: (current?.count ?? 0) + 1 })),
    ).then(
      (stop) => {
        if (active) unlisten = stop;
        else stop();
      },
      () => undefined,
    );
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);
  return opened;
}

interface ShellProps {
  /** The first setup has just ended, so the shell fades in. */
  arriving: boolean;
  popup: FocusRequest | null;
  onRestartSetup: () => Promise<void>;
}

function Shell({ arriving, popup, onRestartSetup }: ShellProps) {
  const { view, requestedAt, error, refresh, selectProvider, showMore } = useDashboard();
  const trust = useTrust();
  const updates = useUpdates();
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const now = useNow();
  const compact = useMediaQuery(NARROW_QUERY);
  const [screen, setScreen] = useState<ShellView>('sessions');
  // Settings has a back button; it returns to the screen it was opened from.
  const [previous, setPrevious] = useState<ShellView>('sessions');
  const [section, setSection] = useState<SettingsSection>('general');
  const [selection, setSelection] = useState<Selection | null>(null);
  // The pending count the user acknowledged; a different count asks again.
  const [acknowledgedCount, setAcknowledgedCount] = useState<number | null>(null);
  const [retrying, setRetrying] = useState(false);
  // The notification history is one of the two things the side panel can show, never both.
  const [historyOpen, setHistoryOpen] = useState(false);
  // The animation previews (opened from Settings) take the side panel the same way, next to the
  // desk Vie that plays them.
  const [vieOpen, setVieOpen] = useState(false);
  const [focusRequest, setFocusRequest] = useState<FocusRequest | null>(null);
  const [servedPopup, setServedPopup] = useState<FocusRequest | null>(null);
  if (popup && popup !== servedPopup) {
    setServedPopup(popup);
    setScreen('sessions');
    if (!isLimitPopup(popup.receipt)) {
      setSelection(null);
      setVieOpen(false);
      setHistoryOpen(true);
      setFocusRequest(popup);
    }
  }
  const usage = useUsage(view?.revision ?? null);
  // A session's notice is already on the desk and in the centre; only a limit needs the toast.
  useLiveNotice(({ limit }) => {
    if (!limit) return;
    show(
      t('limits.toast', {
        title: t(LIMIT_TITLE[limit.kind], { provider: PROVIDER_NAME[limit.provider] }),
        detail: noticeText(i18n, limit),
      }),
    );
  });
  useAnnouncements(view, requestedAt);

  const starting = view === null || view.health.phase === 'starting';
  const waiting = view && !starting ? waitingTotal(view.sessionCounts) : null;
  const unread = view && !starting ? unreadTotal(view.notificationCounts) : null;
  const announced = useWaitingAnnouncement(waiting);
  const sessions = useMemo(() => (view ? sessionIndex(view) : null), [view]);
  // One colour per note wherever it shows: desk, session card and detail panel.
  const tones = useMemo(
    () =>
      deskTones(
        view && sessions
          ? deskNotes(view.notifications, view.moreNotifications, sessions).notes.map(
              (note) => note.receipt,
            )
          : [],
      ),
    [view, sessions],
  );

  const pendingCount = view?.pendingSummary?.count ?? 0;
  const pendingAcknowledged = pendingCount > 0 && acknowledgedCount === pendingCount;

  const open = useCallback<OpenSession>((ref, focus = 'title') => {
    setHistoryOpen(false);
    setVieOpen(false);
    setFocusRequest(null);
    setSelection((current) => ({
      ref: { provider: ref.provider, sessionId: ref.sessionId },
      focus,
      count: (current?.count ?? 0) + 1,
    }));
  }, []);
  const close = useCallback(() => setSelection(null), []);
  const closeHistory = useCallback(() => {
    setHistoryOpen(false);
    // A popup's request is served once; opening the history later starts fresh.
    setFocusRequest(null);
  }, []);
  const toggleHistory = () => {
    if (historyOpen) {
      closeHistory();
      return;
    }
    setSelection(null);
    setVieOpen(false);
    setHistoryOpen(true);
  };
  const onChanged = useCallback(() => void refresh(), [refresh]);
  const showMoreOf = useCallback(
    async (sections: readonly SectionKind[]) => {
      for (const section of sections) await showMore(section);
    },
    [showMore],
  );

  const retry = async () => {
    setRetrying(true);
    try {
      if (runtimeNeedsRetry(view)) await api.retryRuntime();
    } catch (thrown) {
      show(errorMessage(i18n, toAppError(thrown)));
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
      show(errorMessage(i18n, toAppError(thrown)));
    }
  };

  const openSettings = (next: SettingsSection = 'general') => {
    if (screen !== 'settings') setPrevious(screen);
    setScreen('settings');
    setSection(next);
    setFocusRequest(null);
    // The side panels belong to the Sessions and History screens.
    setSelection(null);
    setHistoryOpen(false);
    setVieOpen(false);
    if (next === 'integrations') void trust.reload();
    // The new version is on that screen.
    if (next === 'about') updates.acknowledge();
  };
  const navigate = (next: ShellView) => {
    if (next === 'settings') {
      openSettings();
      return;
    }
    setScreen(next);
    setFocusRequest(null);
    setVieOpen(false);
  };
  const tryAnimations = () => {
    setScreen('sessions');
    setSelection(null);
    closeHistory();
    setVieOpen(true);
  };
  // A screen that has its own content, whatever the runtime is doing.
  const standalone = screen === 'settings';

  const strip: StripItem[] = view ? stripItems(t, view, pendingAcknowledged) : [];
  if (updates.announced) strip.push(newVersion(t, updates.announced));
  if (error) strip.unshift(view ? staleView(t) : loadFailed(t));

  const content = () => {
    if (screen === 'settings') {
      return (
        <Settings
          section={section}
          onSection={openSettings}
          trust={trust}
          updates={updates}
          onRestartSetup={onRestartSetup}
          onTryAnimations={tryAnimations}
        />
      );
    }
    if (view && isStartupFailure(view)) {
      return (
        <StartupFailed
          onRetry={() => void retry()}
          busy={retrying}
          detail={`phase=${view.health.phase} · startupFailed`}
        />
      );
    }
    if (starting) return error ? null : <SkeletonList count={4} label={t('app.loading')} />;
    const selectedKey = selection ? sessionKey(selection.ref) : null;
    if (screen === 'history') {
      return (
        <History
          view={view}
          now={now}
          selectedKey={selectedKey}
          onOpen={open}
          onShowMore={(sections) => void showMoreOf(sections)}
        />
      );
    }
    return (
      <Dashboard
        view={view}
        usage={usage}
        now={now}
        selectedKey={selectedKey}
        onOpen={open}
        onShowMore={(sections) => void showMoreOf(sections)}
        onClearFilter={() => void selectProvider('all')}
        onIntegrations={() => openSettings('integrations')}
        onHistory={() => navigate('history')}
      />
    );
  };

  const historyDrawer =
    !standalone && historyOpen && view && !starting ? (
      <Drawer
        open
        onClose={closeHistory}
        title={t('nav.notifications')}
        sessionKey="history"
        closeLabel={t('common.closePanel')}
        resize={{ storageKey: CENTER_WIDTH_KEY, label: t('center.resize') }}
        enter="down"
      >
        <Notifications
          revision={view.revision}
          now={now}
          selectedKey={null}
          onOpen={open}
          onChanged={onChanged}
          focus={focusRequest}
        />
      </Drawer>
    ) : null;

  const vieDrawer =
    screen === 'sessions' && vieOpen ? (
      <Drawer
        open
        onClose={() => setVieOpen(false)}
        title={t('vieSettings.demo.title')}
        sessionKey="vie"
        closeLabel={t('common.closePanel')}
      >
        <VieDemoPanel />
      </Drawer>
    ) : null;

  const drawer =
    historyDrawer ??
    vieDrawer ??
    (!standalone && selection && view ? (
      <SessionDrawer
        target={selection.ref}
        focus={selection.focus}
        openCount={selection.count}
        fallback={sessions?.get(sessionKey(selection.ref))}
        revision={view.revision}
        now={now}
        onClose={close}
        onChanged={onChanged}
      />
    ) : null);

  const showPicker = !standalone && view !== null && !starting;

  return (
    <PaperTonesContext value={tones}>
      <div className="app" data-arriving={arriving || undefined}>
        <Sidebar view={screen} onNavigate={navigate} waiting={waiting} compact={compact} />
        <main className="main">
          <Header
            title={t(NAV_TITLE[screen])}
            chip={view ? chipFor(t, view.health) : null}
            compact={compact}
            onBack={screen === 'settings' ? () => navigate(previous) : undefined}
            bell={
              showPicker ? (
                <NotificationBell unread={unread} open={historyOpen} onToggle={toggleHistory} />
              ) : undefined
            }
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
                      else if (action === 'integrations') openSettings('integrations');
                      else if (action === 'showUpdate') openSettings('about');
                      else if (action === 'hideUpdate') updates.acknowledge();
                      else void acknowledge();
                    }}
                  />
                )}
                {content()}
              </div>
            </div>
          </DrawerLayout>
          <p className="sr-only" role="status" aria-live="polite">
            {announced === null ? '' : t('app.waitingAnnouncement', { count: announced })}
          </p>
        </main>
      </div>
    </PaperTonesContext>
  );
}

/**
 * The first setup before everything else, then the production shell (D.4 §21): sidebar, header,
 * system strip, Dashboard and detail panel. Only one of them is mounted, so there is never more
 * than one 3D Vie. A setup that is over, was never needed or cannot be read leaves no trace.
 */
export function App() {
  useTrayLanguage(useI18n().locale);
  const [setup, setSetup] = useState<'open' | 'left' | 'none'>('open');
  const close = useCallback((seen: boolean) => setSetup(seen ? 'left' : 'none'), []);
  const restart = useCallback(async () => {
    await api.changeOnboarding({ kind: 'restart' });
    forgetSetupLines();
    setSetup('open');
  }, []);
  const popup = usePopupOpen();
  return (
    <ToastProvider>
      {setup === 'open' ? (
        <Onboarding onClose={close} />
      ) : (
        <Shell arriving={setup === 'left'} popup={popup} onRestartSetup={restart} />
      )}
    </ToastProvider>
  );
}
