import { X } from 'lucide-react';
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';

import type { PopupKind, PopupView } from '../api/types';
import { Button, IconButton, PROVIDER_NAME, ProviderMark, StatusIcon } from '../components/ui';
import { useI18n, type MessageKey } from '../i18n';
import { LIMIT_TITLE, noticeText, resetText } from '../lib/limits';
import type { StatusKind } from '../lib/status';

const TITLE = {
  question: 'popup.title.question',
  permission: 'popup.title.permission',
  otherAttention: 'popup.title.attention',
  readyToReview: 'popup.title.review',
  ...LIMIT_TITLE,
} as const satisfies Record<PopupKind, MessageKey>;

const STATUS_OF = {
  question: 'question',
  permission: 'permission',
  otherAttention: 'attention',
  readyToReview: 'review',
  limitWarning: 'attention',
  limitReached: 'attention',
  limitRenewed: 'activity',
} as const satisfies Record<PopupKind, StatusKind>;

export interface PopupProps {
  view: PopupView;
  onOpen: () => void;
  onClose: () => void;
  /**
   * The pointer is over the popup (true, repeated now and then while it moves) or has left it
   * (false). The backend pauses its timer for a limited lease and lets it continue after the
   * release or when the lease runs out, so a lost "left" never keeps the popup open.
   */
  onHold: (held: boolean) => void;
  /**
   * Where Vie attaches later (VIE_CHARACTER): replaces the provider mark. The popup exposes
   * `data-priority` and `data-kind` for the animation to follow; it owns no
   * lifecycle, so a mascot can never change when a popup opens, closes or is read.
   */
  mascot?: ReactNode;
}

/**
 * One desktop popup (KL-012, D.4 Warm Dark). It states what kind of thing happened and where, and
 * points to the app: the question, the options, the command or any other provider text is never
 * here. Wording never says "done" or "completed": an event that ended a turn is only "ready to
 * review". Pure presentation: opening, closing and the timer live in the backend.
 */
export function Popup({ view, onOpen, onClose, onHold, mascot }: PopupProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const provider = PROVIDER_NAME[view.provider];
  const hold = useHoldLease(onHold);
  // A popup lives for seconds: the time left is worked out once, when it shows.
  const [now] = useState(() => Date.now());
  const { limit } = view;
  return (
    <section
      className="pop"
      aria-label={t('popup.region')}
      data-priority={view.priority}
      data-kind={view.kind}
      onPointerEnter={() => hold(true)}
      onPointerMove={() => hold(true)}
      onPointerLeave={() => hold(false)}
      onPointerCancel={() => hold(false)}
    >
      <div className="pop-head">
        <span className="pop-media">
          {mascot ?? <ProviderMark provider={view.provider} size={36} />}
        </span>
        <div className="pop-main" role={view.priority === 'p1' ? 'alert' : 'status'}>
          <p className="pop-title">
            <StatusIcon kind={STATUS_OF[view.kind]} size={16} />
            <span>{t(TITLE[view.kind], { provider })}</span>
          </p>
          {limit !== null && <p className="pop-project tnum">{noticeText(i18n, limit)}</p>}
          {view.project !== null && (
            <p className="pop-project" aria-label={t('popup.project', { project: view.project })}>
              {view.project}
            </p>
          )}
        </div>
        <IconButton
          size="sm"
          icon={X}
          label={t('popup.close')}
          title={limit ? t('popup.close') : t('popup.closeHint')}
          className="pop-close"
          onClick={onClose}
        />
      </div>
      <div className="pop-foot">
        <p className="pop-hint">
          {(limit && resetText(i18n, limit, now)) ?? t('popup.hint')}
          {view.more > 0 && (
            <>
              {' '}
              <span className="pop-more tnum">{t('popup.more', { count: view.more })}</span>
            </>
          )}
        </p>
        <Button variant="primary" size="sm" onClick={onOpen}>
          {limit ? t('popup.openApp') : t('popup.open')}
        </Button>
      </div>
    </section>
  );
}

/** The backend's lease is renewed at most this often while the pointer moves over the popup. */
const HOLD_RENEW_MS = 2000;

/**
 * Turns pointer signals into hold messages: "held" on entering and every `HOLD_RENEW_MS` while
 * the pointer moves, "released" once on leaving. A popup window that never gets activated may
 * miss `pointerleave`, so leaving the page, losing focus or hiding also release.
 */
function useHoldLease(onHold: (held: boolean) => void): (held: boolean) => void {
  const state = useRef({ held: false, sentAt: 0 });
  const latest = useRef(onHold);
  useEffect(() => {
    latest.current = onHold;
  }, [onHold]);

  const hold = useCallback((next: boolean) => {
    const now = Date.now();
    if (next) {
      if (state.current.held && now - state.current.sentAt < HOLD_RENEW_MS) return;
      state.current = { held: true, sentAt: now };
      latest.current(true);
    } else if (state.current.held) {
      state.current = { held: false, sentAt: now };
      latest.current(false);
    }
  }, []);

  useEffect(() => {
    const release = () => hold(false);
    const hidden = () => {
      if (document.visibilityState === 'hidden') hold(false);
    };
    document.addEventListener('mouseleave', release);
    document.addEventListener('visibilitychange', hidden);
    window.addEventListener('blur', release);
    return () => {
      document.removeEventListener('mouseleave', release);
      document.removeEventListener('visibilitychange', hidden);
      window.removeEventListener('blur', release);
    };
  }, [hold]);

  return hold;
}
