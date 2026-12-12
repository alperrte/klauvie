import { useEffect, useId, useState } from 'react';

import { vieHeroSrc } from '../../assets/provisional';
import type { DashboardView, NotificationItem, SessionView } from '../../api/types';
import { useI18n } from '../../i18n';
import { contentPreview, contentTense, moreQuestions } from '../../lib/content';
import { paperToneFor } from '../../lib/paper';
import { useMediaQuery } from '../../lib/useMediaQuery';
import {
  deskNotes,
  noteSays,
  noteStatusText,
  notificationStatus,
  projectTitle,
  refOf,
  sessionKey,
  whenLabel,
} from '../../lib/sessions';
import { cn } from '../../lib/cn';
import { PROVIDER_NAME, PaperNote, type PaperNoteProps } from '../ui';
import { NoteContent } from './NoteContent';
import type { OpenSession } from './types';

/** How long the pointer rests on a note before its preview opens. */
export const PREVIEW_DELAY_MS = 350;
/** Grace after the pointer leaves the note, so it can travel onto the preview without closing it. */
export const PREVIEW_LEAVE_MS = 150;

export interface DeskProps {
  view: DashboardView;
  sessions: ReadonlyMap<string, SessionView>;
  now: number;
  onOpen: OpenSession;
}

/** "<b>2 sessions</b> are waiting for you, <b>1 session</b> is ready to review." Counts only. */
function Summary({ waiting, review }: { waiting: number; review: number }) {
  const { t } = useI18n();
  if (waiting === 0 && review === 0) return null;
  return (
    <p>
      {waiting > 0 && (
        <>
          <b className="tnum">{t('desk.summaryWaiting', { count: waiting })}</b>{' '}
          {t('desk.summaryWaitingRest', { count: waiting })}
        </>
      )}
      {waiting > 0 && review > 0 && ', '}
      {review > 0 && (
        <>
          <b className="tnum">{t('desk.summaryReview', { count: review })}</b>{' '}
          {t('desk.summaryReviewRest', { count: review })}
        </>
      )}
      .
    </p>
  );
}

/** Width of `.note-preview`, so a preview that would leave the window can end at the note's edge. */
const PREVIEW_WIDTH = 300;

function endsOutsideWindow(left: number): boolean {
  return left + PREVIEW_WIDTH > window.innerWidth - 12;
}

function isKeyboardFocus(target: HTMLElement): boolean {
  try {
    return target.matches(':focus-visible');
  } catch {
    return false;
  }
}

interface DeskNoteProps {
  note: NotificationItem;
  session: SessionView | undefined;
  index: number;
  title: string;
  statusText: string;
  time: string;
  says: string | undefined;
  preview: string | undefined;
  more: string | undefined;
  label: string;
  onOpen: () => void;
}

/**
 * One note on the desk. With content, resting the pointer on it for a moment, or focusing it with
 * the keyboard, opens a compact read-only preview of the question, its options or the permission.
 * Showing the preview never reads, dismisses or answers anything. Esc closes it.
 */
function DeskNote({ note, session, onOpen, ...text }: DeskNoteProps) {
  const previewId = useId();
  const [visible, setVisible] = useState(false);
  const [alignEnd, setAlignEnd] = useState(false);
  /** Left edge of the note while the pointer rests on it, `null` otherwise. */
  const [pointerAt, setPointerAt] = useState<number | null>(null);
  const content = note.content;
  const tone = paperToneFor(note.receipt);

  useEffect(() => {
    if (pointerAt === null) return;
    const timer = window.setTimeout(() => {
      setAlignEnd(endsOutsideWindow(pointerAt));
      setVisible(true);
    }, PREVIEW_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [pointerAt]);

  /** The pointer left the note or the preview; it closes unless it arrives on the other one. */
  const [leaving, setLeaving] = useState(false);
  useEffect(() => {
    if (!leaving) return;
    const timer = window.setTimeout(() => {
      setVisible(false);
      setLeaving(false);
    }, PREVIEW_LEAVE_MS);
    return () => window.clearTimeout(timer);
  }, [leaving]);

  const hide = () => {
    setLeaving(false);
    setPointerAt(null);
    setVisible(false);
  };
  const hideSoon = () => {
    setPointerAt(null);
    setLeaving(true);
  };
  const keepOpen = () => setLeaving(false);

  // Esc closes the preview wherever the pointer or focus is, and does not also close the panel.
  useEffect(() => {
    if (!visible) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.stopPropagation();
      hide();
    };
    document.addEventListener('keydown', onKey, true);
    return () => document.removeEventListener('keydown', onKey, true);
  }, [visible]);
  const buttonProps: PaperNoteProps['buttonProps'] = content
    ? {
        onPointerEnter: (event) => {
          keepOpen();
          if (event.pointerType !== 'touch') {
            setPointerAt(event.currentTarget.getBoundingClientRect().left);
          }
        },
        onPointerLeave: hideSoon,
        onFocus: (event) => {
          // Only keyboard focus opens it: a click focuses the button and opens the drawer instead.
          if (isKeyboardFocus(event.target)) {
            setAlignEnd(endsOutsideWindow(event.currentTarget.getBoundingClientRect().left));
            setVisible(true);
          }
        },
        onBlur: hide,
      }
    : undefined;

  return (
    <li className="desk-note">
      <PaperNote
        tone={tone}
        index={text.index}
        provider={note.provider}
        title={text.title}
        status={notificationStatus(note.kind)}
        statusText={text.statusText}
        time={text.time}
        {...(text.says ? { says: text.says } : {})}
        {...(text.preview ? { preview: text.preview } : {})}
        {...(text.more ? { previewMore: text.more } : {})}
        label={text.label}
        {...(visible ? { describedBy: previewId } : {})}
        {...(buttonProps ? { buttonProps } : {})}
        onOpen={() => {
          hide();
          onOpen();
        }}
      />
      {content && visible && (
        <div
          id={previewId}
          role="tooltip"
          className={cn('note-preview', `paper-${tone}`, alignEnd && 'note-preview-end')}
          onPointerEnter={keepOpen}
          onPointerLeave={hideSoon}
        >
          <NoteContent content={content} tense={contentTense(note, session)} compact />
        </div>
      )}
    </li>
  );
}

/**
 * Vie's desk (D.4, D.3 §5 Dengeli). Notes come from unread notifications: one per session, P1
 * first, at most three. Vie's sentence is voice only; every fact is also in the list below.
 */
export function Desk({ view, sessions, now, onOpen }: DeskProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const headingId = useId();
  // Mirrors the CSS that hides Vie's sentence on short, narrow windows (dashboard.css), so the
  // accessible name always contains exactly the visible text.
  const sentenceHidden = useMediaQuery('(max-width: 899.98px) and (max-height: 640px)');
  const desk = deskNotes(view.notifications, view.moreNotifications, sessions);

  if (desk.notes.length === 0) {
    return (
      <section aria-labelledby={headingId} className="desk desk-empty">
        <img src={vieHeroSrc} alt="" aria-hidden="true" className="desk-vie" />
        <div className="desk-say">
          <h2 id={headingId}>{t('desk.empty')}</h2>
        </div>
      </section>
    );
  }

  return (
    <section aria-labelledby={headingId} className="desk">
      <img src={vieHeroSrc} alt="" aria-hidden="true" className="desk-vie" />
      <div className="desk-say">
        <h2 id={headingId}>{t('desk.greeting')}</h2>
        <Summary waiting={view.sections.waiting.total} review={view.sections.review.total} />
      </div>
      <ul className="desk-notes" aria-label={t('desk.notes')}>
        {desk.notes.map((note, index) => {
          const session = sessions.get(sessionKey(note));
          const title = projectTitle(i18n, session);
          const kind = notificationStatus(note.kind);
          const time = whenLabel(i18n, note.createdAt, now);
          const lastKnown = session?.freshness === 'lastKnown';
          const statusText = noteStatusText(i18n, kind, session);
          // The provider's own text takes the place of Vie's sentence, so the note keeps its
          // size. A note from the previous run has no sentence: Vie never claims a current wait.
          const preview = contentPreview(i18n, note.content);
          const more = moreQuestions(i18n, note.content);
          const says = preview || lastKnown ? undefined : noteSays(i18n, kind);
          const body = sentenceHidden ? [] : [says, preview, more];
          return (
            <DeskNote
              key={note.receipt}
              note={note}
              session={session}
              index={index}
              title={title}
              statusText={statusText}
              time={time}
              says={says}
              preview={preview}
              more={more}
              label={t('desk.noteLabel', {
                summary: [title, ...body, statusText, time].filter(Boolean).join(' '),
                provider: PROVIDER_NAME[note.provider],
              })}
              onOpen={() => onOpen(refOf(note))}
            />
          );
        })}
        {desk.rest > 0 && (
          <li className="desk-more tnum">
            {t(desk.restIsLowerBound ? 'desk.moreAtLeast' : 'desk.more', { count: desk.rest })}
          </li>
        )}
      </ul>
    </section>
  );
}
