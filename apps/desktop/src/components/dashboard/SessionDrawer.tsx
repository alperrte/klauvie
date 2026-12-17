import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { Check, ChevronRight, Code, Copy, FolderOpen, History, X } from 'lucide-react';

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
  Surface,
} from '../../api/types';
import { useI18n, type I18n } from '../../i18n';
import { cn } from '../../lib/cn';
import { contentTense } from '../../lib/content';
import { usePaperTone } from '../../lib/paperTones';
import {
  agentName,
  domainState,
  drawerTime,
  isStillWaiting,
  isUnread,
  kindLabel,
  noteSays,
  notificationStatus,
  projectTitle,
  sessionLabel,
  sessionStatus,
  statusSentence,
  whenLabel,
} from '../../lib/sessions';
import { absolute } from '../../lib/time';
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
import { surfaceLabel, useSessionActions } from './actions';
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
  surfaceOf: (session: SessionView) => Surface | undefined;
  onClose: () => void;
  /** A notification changed: the dashboard refreshes its notes. */
  onChanged: () => void;
}

function StatusCard({ session, now }: { session: SessionView; now: number }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { triggerProps, panelProps } = useDisclosure();
  const kind = sessionStatus(session);
  const lastKnown = session.freshness === 'lastKnown';
  const label = sessionLabel(i18n, session);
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
      <p>{statusSentence(i18n, session)}</p>
      {kind === 'agents' && (
        <ul aria-label={t('agents.listLabel')} className="stcard-agents">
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
  onRead,
  onDismiss,
}: {
  item: NotificationItem;
  now: number;
  busy: boolean;
  /** The note's session, to tell a waiting note from a resolved one. */
  session?: SessionView | undefined;
  onRead: (item: NotificationItem) => void;
  onDismiss?: (item: NotificationItem) => void;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const toneOf = usePaperTone();
  const kind = notificationStatus(item.kind);
  const says = noteSays(i18n, kind);
  const read = item.readAt !== null;
  const tense = contentTense(item, session);
  // Vie speaks only while the wait is current; a session from the previous run gets no sentence.
  const speaks =
    isUnread(item) && says && session?.freshness !== 'lastKnown' && isStillWaiting(item, session);
  return (
    <PaperSlip tone={toneOf(item.receipt)}>
      {speaks && <PaperSays>{`${says} ${t('vie.assurance')}`}</PaperSays>}
      {item.content && <NoteContent content={item.content} tense={tense} />}
      <PaperFoot status={kind}>
        <span className="paper-time tnum">{noteLine(i18n, item, now)}</span>
      </PaperFoot>
      <PaperActions>
        <PaperButton
          icon={Check}
          aria-disabled={read || busy || undefined}
          onClick={() => {
            if (!read && !busy) onRead(item);
          }}
        >
          {read ? t('drawer.read') : t('drawer.markRead')}
        </PaperButton>
        {onDismiss && (
          <PaperButton
            icon={X}
            aria-disabled={busy || undefined}
            onClick={() => {
              if (!busy) onDismiss(item);
            }}
          >
            {t('drawer.dismiss')}
          </PaperButton>
        )}
      </PaperActions>
    </PaperSlip>
  );
}

function TechDetails({
  session,
  now,
  surface,
  defaultOpen,
  buttonRef,
}: {
  session: SessionView;
  now: number;
  surface: Surface | undefined;
  defaultOpen: boolean;
  buttonRef: React.RefObject<HTMLButtonElement | null>;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const { triggerProps, panelProps } = useDisclosure(defaultOpen);
  const actions = useSessionActions();
  return (
    <>
      <button ref={buttonRef} type="button" className="tech" {...triggerProps}>
        <Icon icon={Code} size={16} />
        {t('tech.title')}
        <span className="tech-hint">{t('tech.hint')}</span>
        <Icon icon={ChevronRight} size={16} className="others-chevron" />
      </button>
      <div {...panelProps}>
        <h3 className="sr-only">{t('tech.title')}</h3>
        <dl className="tech-list">
          <div>
            <dt>{t('tech.sessionId')}</dt>
            <dd className="tech-id">
              <span className="mono-text">{session.sessionId}</span>
              <IconButton
                icon={Copy}
                size="sm"
                label={t('menu.copyId')}
                onClick={() => void actions.copyId(session.sessionId)}
              />
            </dd>
          </div>
          <div>
            <dt>{t('tech.workspace')}</dt>
            <dd className={cn(session.workspace !== null && 'mono-text')}>
              {session.workspace ?? t('common.unknown')}
            </dd>
          </div>
          <div>
            <dt>{t('tech.configurationId')}</dt>
            <dd className={cn(session.configurationId !== null && 'mono-text')}>
              {session.configurationId ?? t('common.unknown')}
            </dd>
          </div>
          <div>
            <dt>{t('tech.providerSource')}</dt>
            <dd>
              {PROVIDER_NAME[session.provider]} ·{' '}
              {surface
                ? t('tech.surfaceDeclared', { surface: surfaceLabel(i18n, surface) })
                : t('common.unknown')}
            </dd>
          </div>
          <div>
            <dt>{t('tech.domainState')}</dt>
            <dd className="mono-text">{domainState(session)}</dd>
          </div>
          <div>
            <dt>{t('tech.times')}</dt>
            <dd className="tnum">
              {t('tech.lastEvent', { when: absolute(i18n, session.lastSeenAt) })}
              {session.stateChangedAt !== null &&
                ` · ${t('tech.stateChanged', { when: absolute(i18n, session.stateChangedAt) })}`}
              {session.lastActivity &&
                ` · ${t('tech.lastActivity', { when: whenLabel(i18n, session.lastActivity.at, now) })}`}
            </dd>
          </div>
          <div>
            <dt>{t('tech.reliability')}</dt>
            <dd>
              <FreshnessText freshness={session.freshness} />
            </dd>
          </div>
        </dl>
      </div>
    </>
  );
}

/**
 * Session detail panel (DASHBOARD §11–§12, D.4). Opening it marks nothing read. Mark as read and Dismiss
 * touch only the notification, never the agent. "Go to session" stays off until it is verified.
 */
export function SessionDrawer({
  target,
  focus,
  openCount,
  fallback,
  revision,
  now,
  surfaceOf,
  onClose,
  onChanged,
}: SessionDrawerProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const actions = useSessionActions();
  // Each response is stored with the session it belongs to, so another session never shows it.
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [busy, setBusy] = useState(false);
  const notesRef = useRef<HTMLHeadingElement>(null);
  const techRef = useRef<HTMLButtonElement>(null);
  const notesInfo = useDisclosure();
  const dlineId = useId();
  const { provider, sessionId } = target;
  const key = `${provider}:${sessionId}`;
  const current = loaded?.key === key ? loaded : null;
  const data = current?.view ?? null;
  const loadError = current?.error ?? null;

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

  // Menu shortcuts (§6.5): focus the notifications heading or the tech button.
  useEffect(() => {
    if (focus === 'notifications') notesRef.current?.focus();
    if (focus === 'tech') {
      techRef.current?.scrollIntoView({ block: 'nearest' });
      techRef.current?.focus();
    }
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
  const surface = session ? surfaceOf(session) : undefined;
  const ref = { provider, sessionId };

  const footer = (
    <>
      <div className="pacts">
        <Button variant="primary" disabled aria-describedby={dlineId}>
          {t('drawer.goToSession')}
        </Button>
        {session?.workspace != null && (
          <IconButton
            icon={FolderOpen}
            variant="base"
            label={t('drawer.openFolder')}
            onClick={() => void actions.openFolder(ref)}
          />
        )}
      </div>
      <p id={dlineId} className="dline">
        {t('drawer.goDisabled')}
      </p>
    </>
  );

  return (
    <Drawer
      open
      onClose={onClose}
      title={<span className={cn(session?.projectName == null && 'card-unnamed')}>{title}</span>}
      sessionKey={`${provider}:${sessionId}`}
      leading={<ProviderMark provider={provider} size={40} />}
      footer={footer}
    >
      <p className="dr-sub">{PROVIDER_NAME[provider]}</p>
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
        <b>{t('drawer.explainRead')}</b> {t('drawer.explainAnd')}{' '}
        <b>{t('drawer.explainDismiss')}</b> {t('drawer.explainRest')}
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
                  onRead={(note) => void mutate(() => api.markRead(note.receipt))}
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
                <NoteSlip
                  item={item}
                  now={now}
                  busy={busy}
                  onRead={(note) => void mutate(() => api.markRead(note.receipt))}
                />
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

      {session && (
        <TechDetails
          key={openCount}
          session={session}
          now={now}
          surface={surface}
          defaultOpen={focus === 'tech'}
          buttonRef={techRef}
        />
      )}
    </Drawer>
  );
}
