import { useId } from 'react';

import { vieHeroSrc } from '../../assets/provisional';
import type { DashboardView, SessionView } from '../../api/types';
import { paperToneFor } from '../../lib/paper';
import { useMediaQuery } from '../../lib/useMediaQuery';
import {
  NOTE_SAYS,
  deskNotes,
  notificationStatus,
  projectTitle,
  refOf,
  sessionKey,
  whenLabel,
} from '../../lib/sessions';
import { statusLabel } from '../../lib/status';
import { PROVIDER_NAME, PaperNote } from '../ui';
import type { OpenSession } from './types';

export interface DeskProps {
  view: DashboardView;
  sessions: ReadonlyMap<string, SessionView>;
  now: number;
  onOpen: OpenSession;
}

/** "<b>2 oturum</b> seni bekliyor, <b>1 oturum</b> incelemeye hazır." Counts only, no durations. */
function Summary({ waiting, review }: { waiting: number; review: number }) {
  if (waiting === 0 && review === 0) return null;
  return (
    <p>
      {waiting > 0 && (
        <>
          <b className="tnum">{waiting} oturum</b> seni bekliyor
        </>
      )}
      {waiting > 0 && review > 0 && ', '}
      {review > 0 && (
        <>
          <b className="tnum">{review} oturum</b> incelemeye hazır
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
          <h2 id={headingId}>Masa boş, okunmamış not yok.</h2>
        </div>
      </section>
    );
  }

  return (
    <section aria-labelledby={headingId} className="desk">
      <img src={vieHeroSrc} alt="" aria-hidden="true" className="desk-vie" />
      <div className="desk-say">
        <h2 id={headingId}>Hey Boss! Bunlara bir bakalım mı?</h2>
        <Summary waiting={view.sections.waiting.total} review={view.sections.review.total} />
      </div>
      <ul className="desk-notes" aria-label="Vie'nin notları: okunmamış bildirimler">
        {desk.notes.map((note, index) => {
          const session = sessions.get(sessionKey(note));
          const title = projectTitle(session);
          const kind = notificationStatus(note.kind);
          const time = whenLabel(note.createdAt, now);
          const says = NOTE_SAYS[kind];
          return (
            <li key={note.receipt}>
              <PaperNote
                tone={paperToneFor(note.receipt)}
                index={index}
                provider={note.provider}
                title={title}
                status={kind}
                time={time}
                {...(says ? { says } : {})}
                label={`${[title, sentenceHidden ? undefined : says, statusLabel(kind), time].filter(Boolean).join(' ')}. ${PROVIDER_NAME[note.provider]}. Ayrıntıyı aç`}
                onOpen={() => onOpen(refOf(note))}
              />
            </li>
          );
        })}
        {desk.rest > 0 && (
          <li className="desk-more tnum">
            {desk.restIsLowerBound ? `En az ${desk.rest} not daha` : `+${desk.rest} not daha`}
          </li>
        )}
      </ul>
    </section>
  );
}
