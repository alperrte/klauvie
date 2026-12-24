import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { FolderOpen, History, X } from 'lucide-react';

import { api, errorMessage, toAppError } from '../../api/client';
import { isStale } from '../../api/useDashboard';
import type {
  AppError,
  NotificationItem,
  NotificationList,
  Revision,
  SessionNotificationsView,
  SessionRef,
  SessionView,
} from '../../api/types';
import { useI18n, type I18n } from '../../i18n';
import { cn } from '../../lib/cn';
import { contentTense } from '../../lib/content';
import { usePaperTone } from '../../lib/paperTones';
import {
  agentName,
  drawerTime,
  isStillWaiting,
  newestAttention,
  isUnread,
  kindLabel,
  noteSays,
  notificationStatus,
  projectTitle,
  sessionLabel,
  sessionName,
  sessionStatus,
  statusSentence,
  whenLabel,
} from '../../lib/sessions';
import { STATUS, TONE_CLASS } from '../../lib/status';
import {
  Button,
  Disclosure,
  Drawer,
  Icon,
  IconButton,
  InfoButton,
  InfoText,
  PROVIDER_NAME,
  PaperActions,
  PaperButton,
  PaperFoot,
  PaperSays,
  PaperSlip,
  ProviderMark,
  StatusIcon,
  useDisclosure,
  useToast,
} from '../ui';
import { useSessionActions } from './actions';
import { NoteContent } from './NoteContent';
import type { DrawerFocus } from './types';

/** The long explanation of freshness: a bold lead sentence, then the rest. */
function FreshnessText({ freshness }: { freshness: SessionView['freshness'] }) {
  const { t } = useI18n();
  return (
    <>
      <b>{t(`drawer.fresh.${freshness}.lead`)}</b> {t(`drawer.fresh.${freshness}.body`)}
    </>
  );
}

interface Loaded {
  key: string;
  view: SessionNotificationsView | null;
  /** Kept as the typed error and written at render, so a language switch rewrites it. */
  error: AppError | null;
}

export interface SessionDrawerProps {
  target: SessionRef;
  focus: DrawerFocus;
  /** Opening counter: the same session opened again re-applies `focus`. */
  openCount: number;
  /** The card's copy of the session, shown until the panel's own view arrives. */
  fallback: SessionView | undefined;
  /** Dashboard revision: a newer one refetches the panel. */
  revision: Revision | undefined;
  now: number;
  onClose: () => void;
  /** A notification changed: the dashboard refreshes its notes. */
  onChanged: () => void;
}

function StatusCard({ session, now }: { session: SessionView; now: number }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { triggerProps, panelProps } = useDisclosure();
  const kind = sessionStatus(session, now);
  const lastKnown = session.freshness === 'lastKnown';
  const label = sessionLabel(i18n, session, now);
  return (
    <section aria-label={t('drawer.status')} className="stcard">
      <div className="stcard-row">
        <span className={cn('stcard-big card-status', TONE_CLASS[STATUS[kind].tone])}>
          <StatusIcon kind={kind} lastKnown={lastKnown} />
          {label}
        </span>
        <InfoButton question={t('drawer.freshQuestion')} {...triggerProps} />
      </div>
      <InfoText {...panelProps}>
        <FreshnessText freshness={session.freshness} />
      </InfoText>
      <p className="stcard-t tnum">
        {drawerTime(i18n, session, now)} · {t(`drawer.fresh.${session.freshness}.short`)}
      </p>
      <p>{statusSentence(i18n, session, now)}</p>
      {(kind === 'agents' || kind === 'stopped' || kind === 'quiet') &&
        session.agents.length > 0 && (
          <ul
            aria-label={t(kind === 'agents' ? 'agents.listLabel' : 'agents.lastListLabel')}
            className="stcard-agents"
          >
            {session.agents.map((agent, index) => (
              // Agent ids stay in Rust; the list order is the provider's and stable per view.
              <li key={index}>{agentName(i18n, agent)}</li>
            ))}
          </ul>
        )}
    </section>
  );
}

/** "P1 · Permission request · 2:16 PM · unread" or "… · read 2:20 PM · dismissed 2:30 PM" (§12). */
function noteLine(i18n: I18n, item: NotificationItem, now: number): string {
  const parts = [
    item.priority.toUpperCase(),
    kindLabel(i18n, notificationStatus(item.kind)),
    whenLabel(i18n, item.createdAt, now),
    item.readAt === null
      ? i18n.t('drawer.noteUnread')
      : i18n.t('drawer.noteRead', { when: whenLabel(i18n, item.readAt, now) }),
  ];
  if (item.dismissedAt !== null) {
    parts.push(i18n.t('drawer.noteDismissed', { when: whenLabel(i18n, item.dismissedAt, now) }));
  }
  return parts.join(' · ');
}

function NoteSlip({
  item,
  now,
  busy,
  session,
  superseded = false,
  onDismiss,
}: {
  item: NotificationItem;
  now: number;
  busy: boolean;
  /** The note's session, to tell a waiting note from a resolved one. */
  session?: SessionView | undefined;
  /** The session has asked for something newer since, so this note no longer claims the wait. */
  superseded?: boolean;
  onDismiss?: (item: NotificationItem) => void;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const toneOf = usePaperTone();
  const kind = notificationStatus(item.kind);
  const says = noteSays(i18n, kind);
  const described = contentTense(item, session);
  const tense = superseded && described === 'waiting' ? 'past' : described;
  // "Waiting for your answer" is a current status; the line beside it still names the kind.
  const waitIsOver = item.kind.kind === 'needsAttention' && tense !== 'waiting';
  // Vie speaks only while the wait is current; a session from the previous run gets no sentence.
  const speaks =
    isUnread(item) &&
    says &&
    !superseded &&
    session?.freshness !== 'lastKnown' &&
    isStillWaiting(item, session);
  return (
    <PaperSlip tone={toneOf(item.receipt)}>
      {speaks && <PaperSays>{`${says} ${t('vie.assurance')}`}</PaperSays>}
      {item.content && <NoteContent content={item.content} tense={tense} />}
      <PaperFoot status={waitIsOver ? undefined : kind}>
        <span className="paper-time tnum">{noteLine(i18n, item, now)}</span>
      </PaperFoot>
      {onDismiss && (
        <PaperActions>
          <PaperButton
            icon={X}
            aria-disabled={busy || undefined}
            onClick={() => {
              if (!busy) onDismiss(item);
            }}
          >
            {t('drawer.dismiss')}
          </PaperButton>
        </PaperActions>
      )}
    </PaperSlip>
  );
}

/**
 * "Go to session" and "Open folder". When the conversation was not shown, the line below the
 * buttons says why and what to do; it stays until the next try, because the way out is in VS Code.
 */
function DrawerActions({ target, hasFolder }: { target: SessionRef; hasFolder: boolean }) {
  const i18n = useI18n();
  const { t } = i18n;
  const actions = useSessionActions();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const lineId = useId();

  const go = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.openSession(target);
    } catch (thrown) {
      setError(toAppError(thrown));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="pacts">
        <Button
          variant="primary"
          disabled={busy}
          aria-describedby={lineId}
          onClick={() => void go()}
        >
          {t('drawer.goToSession')}
        </Button>
        {hasFolder && (
          <IconButton
            icon={FolderOpen}
            variant="base"
            label={t('drawer.openFolder')}
            onClick={() => void actions.openFolder(target)}
          />
        )}
      </div>
      <p id={lineId} role="status" className="dline">
        {busy ? t('drawer.goBusy') : error ? errorMessage(i18n, error) : t('drawer.goHint')}
      </p>
    </>
  );
}

/**
 * Session detail panel (DASHBOARD §11–§12, D.4). Opening it marks the session's unread notes read,
 * once per opening (KL-014G.2): reading is not answering, so a waiting request stays on the desk.
 * The slips need no button for it. Dismiss touches only the notification, never the agent.
 */
export function SessionDrawer({
  target,
  focus,
  openCount,
  fallback,
  revision,
  now,
  onClose,
  onChanged,
}: SessionDrawerProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  // Each response is stored with the session it belongs to, so another session never shows it.
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [busy, setBusy] = useState(false);
  const notesRef = useRef<HTMLHeadingElement>(null);
  /** The opening whose unread notes were already marked read: at most once per opening. */
  const readFor = useRef<string | null>(null);
  const notesInfo = useDisclosure();
  const { provider, sessionId } = target;
  const key = `${provider}:${sessionId}`;
  const current = loaded?.key === key ? loaded : null;
  const data = current?.view ?? null;
  const loadError = current?.error ?? null;
  const currentWait = data ? newestAttention(data.active) : undefined;

  const settle = useCallback(
    (request: Promise<SessionNotificationsView>, isCurrent: () => boolean = () => true) =>
      request.then(
        (view) => {
          if (isCurrent()) setLoaded({ key, view, error: null });
        },
        (error: unknown) => {
          if (!isCurrent()) return;
          const failure = toAppError(error);
          setLoaded((previous) => ({
            key,
            view: previous?.key === key ? previous.view : null,
            error: failure,
          }));
        },
      ),
    [key],
  );
  const load = useCallback(
    () => settle(api.sessionNotifications({ provider, sessionId })),
    [settle, provider, sessionId],
  );

  // A new session, or a newer dashboard revision, refetches the panel. A response for a session
  // that is no longer shown is dropped.
  useEffect(() => {
    let active = true;
    void settle(api.sessionNotifications({ provider, sessionId }), () => active);
    return () => {
      active = false;
    };
  }, [settle, provider, sessionId, revision]);

  // Opening the panel is reading its notes. Only the opening's first view counts, so a note the
  // user marks unread later stays unread, and a note that arrives later waits to be read.
  const opening = `${key}#${openCount}`;
  useEffect(() => {
    if (data === null || readFor.current === opening) return;
    readFor.current = opening;
    const receipts = data.active
      .filter((note) => note.readAt === null && note.dismissedAt === null)
      .map((note) => note.receipt);
    if (receipts.length === 0) return;
    api.changeNotifications({ action: 'markRead', target: { kind: 'receipts', receipts } }).then(
      () => {
        void load();
        onChanged();
      },
      (error: unknown) => show(errorMessage(i18n, toAppError(error))),
    );
    // Runs when the opening's first view arrives; later views of the same opening change nothing.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [data, opening]);

  // Menu shortcut (§6.5): focus the notifications heading.
  useEffect(() => {
    if (focus === 'notifications') notesRef.current?.focus();
  }, [focus, openCount]);

  const mutate = async (call: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await call();
    } catch (error) {
      show(errorMessage(i18n, toAppError(error)));
      if (!isStale(error)) return;
    } finally {
      setBusy(false);
    }
    await load();
    onChanged();
  };

  const showMore = (list: NotificationList) =>
    void settle(api.showMoreNotifications({ provider, sessionId }, list));

  const session = data?.session ?? fallback;
  const title = projectTitle(i18n, session);

  return (
    <Drawer
      open
      onClose={onClose}
      title={<span className={cn(session?.projectName == null && 'card-unnamed')}>{title}</span>}
      sessionKey={`${provider}:${sessionId}`}
      leading={<ProviderMark provider={provider} size={40} />}
      footer={
        // Another session, or the same one opened again, starts without the last answer.
        <DrawerActions
          key={`${key}#${openCount}`}
          target={{ provider, sessionId }}
          hasFolder={session?.workspace != null}
        />
      }
    >
      <p className="dr-sub">
        {session
          ? t('card.meta', {
              provider: PROVIDER_NAME[provider],
              session: sessionName(i18n, session),
            })
          : PROVIDER_NAME[provider]}
      </p>
      {loadError && (
        <div className="dr-warn" role="alert">
          <span>{errorMessage(i18n, loadError)}</span>
          <Button size="sm" variant="ghost" onClick={() => void load()}>
            {t('common.retry')}
          </Button>
        </div>
      )}
      {session?.freshness === 'lastKnown' && (
        <p className="dr-warn">
          <Icon icon={History} size={16} className="text-ink-muted" />
          <span>
            <b>{t('drawer.lastKnownBanner.lead')}</b>
            {t('drawer.lastKnownBanner.rest')}
          </span>
        </p>
      )}
      {session && <StatusCard session={session} now={now} />}

      <div className="ph-wrap">
        <h3 ref={notesRef} tabIndex={-1} className="ph">
          {t('drawer.notes')} · <span className="tnum">{data?.activeTotal ?? '…'}</span>
        </h3>
        <InfoButton question={t('drawer.explainQuestion')} {...notesInfo.triggerProps} />
      </div>
      <InfoText {...notesInfo.panelProps}>
        <b>{t('drawer.dismiss')}</b> {t('drawer.explainRest')}
      </InfoText>
      {data && data.active.length === 0 && <p className="dr-empty">{t('drawer.noOpen')}</p>}
      {data && data.active.length > 0 && (
        <>
          <ul className="slips">
            {data.active.map((item) => (
              <li key={item.receipt}>
                <NoteSlip
                  item={item}
                  now={now}
                  busy={busy}
                  session={session}
                  superseded={
                    item.kind.kind === 'needsAttention' && item.receipt !== currentWait?.receipt
                  }
                  onDismiss={(note) => void mutate(() => api.dismiss(note.receipt))}
                />
              </li>
            ))}
          </ul>
          {data.moreActive && (
            <Button
              size="sm"
              variant="ghost"
              className="sec-more"
              onClick={() => showMore('active')}
            >
              {t('common.showMore')}
            </Button>
          )}
          <p className="hint">{t('drawer.hint')}</p>
        </>
      )}
      {data && data.dismissedTotal > 0 && (
        <Disclosure
          className="mt-4"
          summary={
            <>
              {t('drawer.dismissed')} · <span className="tnum">{data.dismissedTotal}</span>
            </>
          }
        >
          <ul className="slips">
            {data.dismissed.map((item) => (
              <li key={item.receipt}>
                <NoteSlip item={item} now={now} busy={busy} />
              </li>
            ))}
          </ul>
          {data.moreDismissed && (
            <Button
              size="sm"
              variant="ghost"
              className="sec-more"
              onClick={() => showMore('dismissed')}
            >
              {t('common.showMore')}
            </Button>
          )}
        </Disclosure>
      )}
    </Drawer>
  );
}
