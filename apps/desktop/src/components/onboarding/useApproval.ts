import { useState, type RefObject } from 'react';

import { api } from '../../api/client';
import type { AppError, Capability, Surface, TrustCandidateView } from '../../api/types';
import type { ProviderGroup } from '../integrations/connection';
import type { TrustState } from '../integrations/useTrust';

export interface Approval {
  /** The configuration on screen in the dialog; null while nothing is asked. */
  asked: TrustCandidateView | null;
  busy: boolean;
  error: AppError | null;
  ask: (candidate: TrustCandidateView) => void;
  cancel: () => void;
  approve: (surface: Surface, capabilities: Capability[]) => void;
}

/** The configuration the user can approve now: a real event has just verified it. */
export function approvable({ state, main }: ProviderGroup): TrustCandidateView | null {
  const candidate = main?.candidate;
  return state === 'approvalNeeded' && candidate?.liveVerified ? candidate : null;
}

/**
 * Klauvie's approval from within the setup. Only the user's own choice in the dialog is sent.
 * The button that opened it is gone once approved, so `next` gets the focus instead.
 */
export function useApproval(
  { apply, reload }: TrustState,
  next: RefObject<HTMLElement | null>,
): Approval {
  const [asked, setAsked] = useState<TrustCandidateView | null>(null);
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
      requestAnimationFrame(() => next.current?.focus({ preventScroll: true }));
    }
    setBusy(false);
  };

  return {
    asked,
    busy,
    error,
    ask: (candidate) => {
      setError(null);
      setAsked(candidate);
    },
    cancel: () => setAsked(null),
    approve: (surface, capabilities) => void approve(surface, capabilities),
  };
}
