import { useCallback, useEffect, useId, useRef, useState } from 'react';
import { Check, ChevronRight, Code, Copy, FolderOpen, History, X } from 'lucide-react';

import { api, errorMessage, toAppError } from '../../api/client';
import { isStale } from '../../api/useDashboard';
import type {
  NotificationItem,
  NotificationList,
  Revision,
  SessionNotificationsView,
  SessionRef,
  SessionView,
  Surface,
} from '../../api/types';
import { cn } from '../../lib/cn';
import { paperToneFor } from '../../lib/paper';
import {
  KIND_LABEL,
  NOTE_SAYS,
  activityLabel,
  domainState,
  drawerTime,
  isStillWaiting,
  isUnread,
  lastKnownLabel,
  notificationStatus,
  projectTitle,
  sessionStatus,
  statusSentence,
  whenLabel,
} from '../../lib/sessions';
import { absolute } from '../../lib/time';
import { STATUS, TONE_CLASS, statusLabel } from '../../lib/status';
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
import { SURFACE_LABEL, useSessionActions } from './actions';
import type { DrawerFocus } from './types';

const FRESHNESS_TEXT = {
  liveVerified: (
    <>
      <b>Bu çalıştırmada doğrulandı.</b> Son olay bu çalıştırmada alındı ve doğrulanan bir kurala
      uydu. Bu, ajanın şu an çalıştığını garanti etmez; yalnız son olayın güvenilir olduğunu söyler.
    </>
  ),
  lastKnown: (
    <>
      <b>Son bilinen.</b> Bu bilgi önceki çalıştırmadan, yerel kayıttan geldi. Klauvie yeniden
      başladığından beri bu oturumdan yeni olay alınmadı; ajanın durumu değişmiş olabilir. Yeni ve
      doğrulanmış bir olay geldiğinde kart canlı bölüme taşınır.
    </>
  ),
} as const;

const FRESHNESS_SHORT = {
  liveVerified: 'Bu çalıştırmada doğrulandı',
  lastKnown: 'Son bilinen · önceki çalıştırmadan',
} as const;

const NOTE_ASSURANCE = 'Ben hiçbir şeye dokunmadım.';

interface Loaded {
  key: string;
  view: SessionNotificationsView | null;
  error: string | null;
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
  const { triggerProps, panelProps } = useDisclosure();
  const kind = sessionStatus(session);
  const lastKnown = session.freshness === 'lastKnown';
  const label = lastKnownLabel(session) ?? statusLabel(kind, activityLabel(session));
  return (
    <section aria-label="Durum" className="stcard">
      <div className="stcard-row">
        <span className={cn('stcard-big card-status', TONE_CLASS[STATUS[kind].tone])}>
          <StatusIcon kind={kind} lastKnown={lastKnown} />
          {label}
        </span>
        <InfoButton question="Bu durum ne kadar güncel?" {...triggerProps} />
      </div>
      <InfoText {...panelProps}>{FRESHNESS_TEXT[session.freshness]}</InfoText>
      <p className="stcard-t tnum">
        {drawerTime(session, now)} · {FRESHNESS_SHORT[session.freshness]}
      </p>
      <p>{statusSentence(session)}</p>
    </section>
  );
}

/** "P1 · İzin isteği · 14:16 · okunmadı" or "… · okundu 14:20 · kapatıldı 14:30" (§12). */
function noteLine(item: NotificationItem, now: number): string {
  const parts = [
    item.priority.toUpperCase(),
    KIND_LABEL[notificationStatus(item.kind)],
    whenLabel(item.createdAt, now),
    item.readAt === null ? 'okunmadı' : `okundu ${whenLabel(item.readAt, now)}`,
  ];
  if (item.dismissedAt !== null) parts.push(`kapatıldı ${whenLabel(item.dismissedAt, now)}`);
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
  const kind = notificationStatus(item.kind);
  const says = NOTE_SAYS[kind];
  const read = item.readAt !== null;
  return (
    <PaperSlip tone={paperToneFor(item.receipt)}>
      {isUnread(item) && says && isStillWaiting(item, session) && (
        <PaperSays>{`${says} ${NOTE_ASSURANCE}`}</PaperSays>
      )}
      <PaperFoot status={kind}>
        <span className="paper-time tnum">{noteLine(item, now)}</span>
      </PaperFoot>
      <PaperActions>
        <PaperButton
          icon={Check}
          aria-disabled={read || busy || undefined}
          onClick={() => {
            if (!read && !busy) onRead(item);
          }}
        >
          {read ? 'Okundu' : 'Okundu olarak işaretle'}
        </PaperButton>
        {onDismiss && (
          <PaperButton
            icon={X}
            aria-disabled={busy || undefined}
            onClick={() => {
              if (!busy) onDismiss(item);
            }}
          >
            Kapat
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
  const { triggerProps, panelProps } = useDisclosure(defaultOpen);
  const actions = useSessionActions();
  return (
    <>
      <button ref={buttonRef} type="button" className="tech" {...triggerProps}>
        <Icon icon={Code} size={16} />
        Teknik ayrıntılar
        <span className="tech-hint">kimlik, yol, kanıt</span>
        <Icon icon={ChevronRight} size={16} className="others-chevron" />
      </button>
      <div {...panelProps}>
        <h3 className="sr-only">Teknik ayrıntılar</h3>
        <dl className="tech-list">
          <div>
            <dt>Oturum kimliği</dt>
            <dd className="tech-id">
              <span className="mono-text">{session.sessionId}</span>
              <IconButton
                icon={Copy}
                size="sm"
                label="Oturum kimliğini kopyala"
                onClick={() => void actions.copyId(session.sessionId)}
              />
            </dd>
          </div>
          <div>
            <dt>Çalışma alanı</dt>
            <dd className={cn(session.workspace !== null && 'mono-text')}>
              {session.workspace ?? 'Bilinmiyor'}
            </dd>
          </div>
          <div>
            <dt>Yapılandırma kimliği</dt>
            <dd className={cn(session.configurationId !== null && 'mono-text')}>
              {session.configurationId ?? 'Bilinmiyor'}
            </dd>
          </div>
          <div>
            <dt>Sağlayıcı · kaynak</dt>
            <dd>
              {PROVIDER_NAME[session.provider]} ·{' '}
              {surface
                ? `${SURFACE_LABEL[surface]} (beyan) · yapılandırmadan türetildi; domain alanı değil`
                : 'Bilinmiyor'}
            </dd>
          </div>
          <div>
            <dt>Domain durumu</dt>
            <dd className="mono-text">{domainState(session)}</dd>
          </div>
          <div>
            <dt>Zamanlar</dt>
            <dd className="tnum">
              Son olay {absolute(session.lastSeenAt)}
              {session.stateChangedAt !== null &&
                ` · durum değişimi ${absolute(session.stateChangedAt)}`}
              {session.lastActivity && ` · son etkinlik ${whenLabel(session.lastActivity.at, now)}`}
            </dd>
          </div>
          <div>
            <dt>Veri güvenilirliği</dt>
            <dd>{FRESHNESS_TEXT[session.freshness]}</dd>
          </div>
        </dl>
      </div>
    </>
  );
}

/**
 * Session detail panel (DASHBOARD §11–§12, D.4). Opening it marks nothing read. Okundu and Kapat
 * touch only the notification, never the agent. "Oturuma git" stays off until it is verified.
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
          const message = errorMessage(toAppError(error));
          setLoaded((previous) => ({
            key,
            view: previous?.key === key ? previous.view : null,
            error: message,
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
      show(errorMessage(toAppError(error)));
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
  const title = projectTitle(session);
  const surface = session ? surfaceOf(session) : undefined;
  const ref = { provider, sessionId };

  const footer = (
    <>
      <div className="pacts">
        <Button variant="primary" disabled aria-describedby={dlineId}>
          Oturuma git
        </Button>
        {session?.workspace != null && (
          <IconButton
            icon={FolderOpen}
            variant="base"
            label="Klasörü aç"
            onClick={() => void actions.openFolder(ref)}
          />
        )}
      </div>
      <p id={dlineId} className="dline">
        Oturuma git, doğrulanana kadar kapalı.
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
          <span>{loadError}</span>
          <Button size="sm" variant="ghost" onClick={() => void load()}>
            Yeniden dene
          </Button>
        </div>
      )}
      {session?.freshness === 'lastKnown' && (
        <p className="dr-warn">
          <Icon icon={History} size={16} className="text-ink-muted" />
          <span>
            <b>Son bilinen</b> · yeniden başlatmadan beri yeni olay yok.
          </span>
        </p>
      )}
      {session && <StatusCard session={session} now={now} />}

      <div className="ph-wrap">
        <h3 ref={notesRef} tabIndex={-1} className="ph">
          Vie'nin notu · <span className="tnum">{data?.activeTotal ?? '…'}</span>
        </h3>
        <InfoButton question="Okundu ve Kapat ne yapar?" {...notesInfo.triggerProps} />
      </div>
      <InfoText {...notesInfo.panelProps}>
        <b>Okundu</b> ve <b>Kapat</b> yalnızca bildirimi etkiler; ajanın durumunu değiştirmez. İkisi
        birbirinden bağımsızdır: okundu işaretlemek kapatmaz, kapatmak okundu işaretlemez. Klasörü
        açmak veya bu paneli açmak hiçbirini yapmaz.
      </InfoText>
      {data && data.active.length === 0 && (
        <p className="dr-empty">Bu oturum için açık bildirim yok.</p>
      )}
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
              Daha fazla göster
            </Button>
          )}
          <p className="hint">
            Okundu: not masadan kalkar, Bildirimler'de durur. Kapat: bildirimi kapatır. İkisi de
            ajanın durumuna dokunmaz.
          </p>
        </>
      )}
      {data && data.dismissedTotal > 0 && (
        <Disclosure
          className="mt-4"
          summary={
            <>
              Kapatılanlar · <span className="tnum">{data.dismissedTotal}</span>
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
              Daha fazla göster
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
