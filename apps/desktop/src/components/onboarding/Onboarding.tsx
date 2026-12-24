import { useEffect, useRef, type ComponentType } from 'react';

import type { OnboardingStep } from '../../api/types';
import { useI18n } from '../../i18n';
import { useVieStage, type VieStageHandle } from '../../vie/useVieStage';
import { BrandMark, Button } from '../ui';
import { OnboardingVie } from './OnboardingVie';
import { ProgressMark } from './ProgressMark';
import { Celebration } from './steps/Celebration';
import { Connections } from './steps/Connections';
import { Preferences } from './steps/Preferences';
import { ProviderApproval } from './steps/ProviderApproval';
import { Providers } from './steps/Providers';
import { Verification } from './steps/Verification';
import { Welcome } from './steps/Welcome';
import { useOnboarding, type OnboardingFlow } from './useOnboarding';
import { useSetupVoice } from './useSetupVoice';

export interface StepProps {
  flow: OnboardingFlow;
  vie: VieStageHandle;
}

const SCREENS: Record<OnboardingStep, ComponentType<StepProps>> = {
  welcome: Welcome,
  preferences: Preferences,
  providers: Providers,
  connections: Connections,
  providerApproval: ProviderApproval,
  verification: Verification,
  celebration: Celebration,
};

export interface OnboardingProps {
  /** The setup has nothing to show any more. `seen`: it was on screen until now. */
  onClose: (seen: boolean) => void;
}

/** The first setup, in the whole window: one Vie, one step at a time around it. */
export function Onboarding({ onClose }: OnboardingProps) {
  const flow = useOnboarding();
  const { status } = flow;
  const seen = useRef(false);

  useEffect(() => {
    if (status === 'open') seen.current = true;
    if (status === 'closed') onClose(seen.current);
  }, [status, onClose]);

  return status === 'open' ? <OnboardingScreen flow={flow} /> : null;
}

function OnboardingScreen({ flow }: { flow: OnboardingFlow }) {
  const { t } = useI18n();
  const { step } = flow;
  const Screen = SCREENS[step];
  const vie = useVieStage({ mood: 'idle', eggs: false });
  useSetupVoice(vie);
  const scroller = useRef<HTMLElement>(null);
  const shown = useRef(step);

  // A new step starts at its top, and the keyboard and screen reader start at its heading.
  useEffect(() => {
    if (shown.current === step) return;
    shown.current = step;
    scroller.current?.scrollTo?.({ top: 0 });
    scroller.current?.querySelector('h1')?.focus({ preventScroll: true });
  }, [step]);

  return (
    <div className="onb">
      <header className="onb-top">
        <BrandMark />
        <ProgressMark step={step} skipped={flow.skipped} />
        {step === 'celebration' ? null : (
          <Button variant="ghost" size="sm" className="onb-skip-all" onClick={flow.skipAll}>
            {t('onboarding.skipAll')}
          </Button>
        )}
      </header>
      <main ref={scroller} className="onb-main" aria-label={t('onboarding.label')}>
        <div className="onb-scene" data-step={step}>
          <OnboardingVie vie={vie} step={step} />
          <Screen flow={flow} vie={vie} />
        </div>
      </main>
    </div>
  );
}
