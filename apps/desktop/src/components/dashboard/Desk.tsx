import { useId } from 'react';

import { vieHeroSrc } from '../../assets/provisional';
import type { DashboardView, SessionView } from '../../api/types';
import { useI18n } from '../../i18n';
import { contentPreview, moreQuestions } from '../../lib/content';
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
import { PROVIDER_NAME, PaperNote } from '../ui';
import type { OpenSession } from './types';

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
            <li key={note.receipt}>
              <PaperNote
                tone={paperToneFor(note.receipt)}
                index={index}
                provider={note.provider}
                title={title}
                status={kind}
                statusText={statusText}
                time={time}
                {...(says ? { says } : {})}
                {...(preview ? { preview } : {})}
                {...(more ? { previewMore: more } : {})}
                label={t('desk.noteLabel', {
                  summary: [title, ...body, statusText, time].filter(Boolean).join(' '),
                  provider: PROVIDER_NAME[note.provider],
                })}
                onOpen={() => onOpen(refOf(note))}
              />
            </li>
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
