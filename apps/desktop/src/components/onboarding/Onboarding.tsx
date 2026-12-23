import { useEffect, useRef, type ComponentType } from 'react';

import type { OnboardingStep } from '../../api/types';
import { useI18n } from '../../i18n';
import { useVieStage, type VieStageHandle } from '../../vie/useVieStage';
import { BrandMark, Button } from '../ui';
import { OnboardingVie } from './OnboardingVie';
import { ProgressMark } from './ProgressMark';
import { Connections } from './steps/Connections';
import { Preferences } from './steps/Preferences';
import { ProviderApproval } from './steps/ProviderApproval';
import { Providers } from './steps/Providers';
import { Welcome } from './steps/Welcome';
import { useOnboarding, type OnboardingFlow } from './useOnboarding';

export interface StepProps {
  flow: OnboardingFlow;
  vie: VieStageHandle;
}

const SCREENS: Partial<Record<OnboardingStep, ComponentType<StepProps>>> = {
  welcome: Welcome,
  preferences: Preferences,
  providers: Providers,
  connections: Connections,
  providerApproval: ProviderApproval,
};

export interface OnboardingProps {
  /** The setup has nothing to show any more. Its stored progress is kept. */
  onClose: () => void;
}

/** The first setup, in the whole window: one Vie, one step at a time around it. */
export function Onboarding({ onClose }: OnboardingProps) {
  const flow = useOnboarding();
  const Screen = SCREENS[flow.step];
  const closed = flow.status === 'closed' || (flow.status === 'open' && !Screen);

  useEffect(() => {
    if (closed) onClose();
  }, [closed, onClose]);

  if (flow.status !== 'open' || !Screen) return null;
  return <OnboardingScreen flow={flow} Screen={Screen} />;
}

function OnboardingScreen({
  flow,
  Screen,
}: {
  flow: OnboardingFlow;
  Screen: ComponentType<StepProps>;
}) {
  const { t } = useI18n();
  const { step } = flow;
  const vie = useVieStage({ mood: 'idle', eggs: false });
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
        <Button variant="ghost" size="sm" className="onb-skip-all" onClick={flow.skipAll}>
          {t('onboarding.skipAll')}
        </Button>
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
