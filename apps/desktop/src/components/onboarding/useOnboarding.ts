import { useCallback, useEffect, useRef, useState } from 'react';

import { api, toAppError } from '../../api/client';
import type {
  AppError,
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

/** Klauvie may still be opening its database: worth one more try before the setup is left out. */
const PASSING: readonly AppError['kind'][] = ['busy', 'timeout'];

const ENDING: readonly OnboardingChange['kind'][] = ['skipAll', 'complete'];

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
  /** Ends the setup from its last step. */
  complete: () => void;
}

/** The first setup's progress. Rust owns it and checks every move; this hook asks and shows. */
export function useOnboarding(): OnboardingFlow {
  const [view, setView] = useState<OnboardingView | null>(null);
  const [step, setStep] = useState<OnboardingStep>('welcome');
  const [unreadable, setUnreadable] = useState(false);
  const [failed, setFailed] = useState(false);
  const [left, setLeft] = useState(false);
  const pending = useRef(false);

  const show = useCallback((next: OnboardingView) => {
    setView(next);
    setStep(next.step);
  }, []);

  const read = useCallback(
    () =>
      api
        .onboarding()
        .catch((error: unknown) => {
          if (PASSING.includes(toAppError(error).kind)) return api.onboarding();
          throw error;
        })
        .then(show, (error: unknown) => {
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
        // The way out always works: a setup that could not be saved as over is offered again.
        if (changes.some((item) => ENDING.includes(item.kind))) setLeft(true);
        else setFailed(true);
      }
    } finally {
      pending.current = false;
    }
  };

  /** Rust takes a change only from a setup that was opened in this run. */
  const send = (item: OnboardingChange) =>
    void (view?.status === 'inProgress' ? change(item) : change({ kind: 'start' }, item));

  const leave = (kind: 'advance' | 'skipStep') => {
    if (!view) return;
    if (step !== view.step) {
      setStep(ONBOARDING_STEPS[ONBOARDING_STEPS.indexOf(step) + 1]!);
      return;
    }
    send({ kind, from: step });
  };

  const revisit = (earlier: OnboardingStep) => {
    setFailed(false);
    setStep(earlier);
  };

  const previous = ONBOARDING_STEPS[ONBOARDING_STEPS.indexOf(step) - 1];
  const open = !left && view !== null && UNFINISHED.includes(view.status);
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
    complete: () => send({ kind: 'complete' }),
  };
}
