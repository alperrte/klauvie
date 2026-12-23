import { useCallback, useEffect, useRef, useState } from 'react';

import { api, toAppError } from '../../api/client';
import type {
  OnboardingChange,
  OnboardingStatus,
  OnboardingStep,
  OnboardingView,
} from '../../api/types';

export const ONBOARDING_STEPS: readonly OnboardingStep[] = [
  'welcome',
  'preferences',
  'providers',
  'connections',
  'providerApproval',
  'verification',
  'celebration',
];

const UNFINISHED: readonly OnboardingStatus[] = ['notStarted', 'inProgress', 'interrupted'];

export interface OnboardingFlow {
  /** `closed`: the setup is over, was never needed, or could not be read. */
  status: 'loading' | 'open' | 'closed';
  /** The step on screen. Going back only changes this, never the stored progress. */
  step: OnboardingStep;
  skipped: readonly OnboardingStep[];
  /** The last change was not saved; the same button tries again. */
  failed: boolean;
  next: () => void;
  skipStep: () => void;
  /** Null on the first step. */
  back: (() => void) | null;
  /** Shows an earlier step again. The stored progress stays where it is. */
  revisit: (step: OnboardingStep) => void;
  skipAll: () => void;
}

/** The first setup's progress. Rust owns it and checks every move; this hook asks and shows. */
export function useOnboarding(): OnboardingFlow {
  const [view, setView] = useState<OnboardingView | null>(null);
  const [step, setStep] = useState<OnboardingStep>('welcome');
  const [unreadable, setUnreadable] = useState(false);
  const [failed, setFailed] = useState(false);
  const pending = useRef(false);

  const show = useCallback((next: OnboardingView) => {
    setView(next);
    setStep(next.step);
  }, []);

  const read = useCallback(
    () =>
      api.onboarding().then(show, (error: unknown) => {
        // The kind only: no path, no payload.
        console.error(`Klauvie could not read the first setup: ${toAppError(error).kind}`);
        setUnreadable(true);
      }),
    [show],
  );

  useEffect(() => {
    void read();
  }, [read]);

  const change = async (...changes: OnboardingChange[]) => {
    if (pending.current) return;
    pending.current = true;
    setFailed(false);
    try {
      for (const item of changes) show(await api.changeOnboarding(item));
    } catch (error) {
      const { kind } = toAppError(error);
      if (kind === 'onboardingMoved') {
        await read();
      } else {
        console.error(`Klauvie could not save the first setup: ${kind}`);
        setFailed(true);
      }
    } finally {
      pending.current = false;
    }
  };

  const leave = (kind: 'advance' | 'skipStep') => {
    if (!view) return;
    if (step !== view.step) {
      setStep(ONBOARDING_STEPS[ONBOARDING_STEPS.indexOf(step) + 1]!);
      return;
    }
    const move: OnboardingChange = { kind, from: step };
    void (view.status === 'inProgress' ? change(move) : change({ kind: 'start' }, move));
  };

  const revisit = (earlier: OnboardingStep) => {
    setFailed(false);
    setStep(earlier);
  };

  const previous = ONBOARDING_STEPS[ONBOARDING_STEPS.indexOf(step) - 1];
  const open = view !== null && UNFINISHED.includes(view.status);
  return {
    status: unreadable ? 'closed' : view === null ? 'loading' : open ? 'open' : 'closed',
    step,
    skipped: view?.skipped ?? [],
    failed,
    next: () => leave('advance'),
    skipStep: () => leave('skipStep'),
    back: previous ? () => revisit(previous) : null,
    revisit,
    skipAll: () => void change({ kind: 'skipAll' }),
  };
}
