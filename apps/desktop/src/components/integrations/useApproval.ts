import { useState, type RefObject } from 'react';

import { api } from '../../api/client';
import type {
  AppError,
  Capability,
  Surface,
  TrustCandidateView,
  TrustRecordView,
} from '../../api/types';
import type { ProviderGroup } from './connection';
import type { TrustState } from './useTrust';

export interface Approval {
  /** The configuration on screen in the dialog; null while nothing is asked. */
  asked: TrustCandidateView | null;
  /** The valid approval being changed; null for a new one. */
  current: TrustRecordView | null;
  busy: boolean;
  error: AppError | null;
  ask: (candidate: TrustCandidateView, current?: TrustRecordView | null) => void;
  cancel: () => void;
  approve: (surface: Surface, capabilities: Capability[]) => void;
}

/** The configuration the user can approve now: a real event has just verified it. */
export function approvable({ state, main }: ProviderGroup): TrustCandidateView | null {
  const candidate = main?.candidate;
  return state === 'approvalNeeded' && candidate?.liveVerified ? candidate : null;
}

/**
 * Klauvie's approval of one configuration. Only the user's own choice in the dialog is sent.
 * The button that opened it is gone once approved, so `next` gets the focus instead.
 */
export function useApproval(
  { apply, reload }: TrustState,
  next: RefObject<HTMLElement | null>,
  onApproved?: () => void,
): Approval {
  const [asked, setAsked] = useState<TrustCandidateView | null>(null);
  const [current, setCurrent] = useState<TrustRecordView | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);

  const approve = async (surface: Surface, capabilities: Capability[]) => {
    if (!asked) return;
    const { provider, configurationId } = asked;
    setBusy(true);
    const failure = await apply(() =>
      api.approvePanelTrust({ provider, configurationId, surface, capabilities }),
    );
    setError(failure);
    if (failure) {
      await reload(); // The connections can still be read; only the approval failed.
    } else {
      setAsked(null);
      onApproved?.();
      requestAnimationFrame(() => next.current?.focus({ preventScroll: true }));
    }
    setBusy(false);
  };

  return {
    asked,
    current,
    busy,
    error,
    ask: (candidate, approved = null) => {
      setError(null);
      setCurrent(approved);
      setAsked(candidate);
    },
    cancel: () => setAsked(null),
    approve: (surface, capabilities) => void approve(surface, capabilities),
  };
}
