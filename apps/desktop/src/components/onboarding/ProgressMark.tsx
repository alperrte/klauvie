import { PawPrint } from 'lucide-react';

import type { OnboardingStep } from '../../api/types';
import { useI18n } from '../../i18n';
import { Icon } from '../ui';
import { ONBOARDING_STEPS } from './useOnboarding';

export interface ProgressMarkProps {
  step: OnboardingStep;
  skipped: readonly OnboardingStep[];
}

/** Where the setup is: a paw print on the current step, a filled dot for each one behind it. */
export function ProgressMark({ step, skipped }: ProgressMarkProps) {
  const { t } = useI18n();
  const current = ONBOARDING_STEPS.indexOf(step);
  return (
    <div
      className="onb-progress"
      role="img"
      aria-label={t('onboarding.progress', {
        current: current + 1,
        total: ONBOARDING_STEPS.length,
      })}
    >
      {ONBOARDING_STEPS.map((item, index) =>
        index === current ? (
          <Icon key={item} icon={PawPrint} size={18} className="onb-paw" />
        ) : (
          <span
            key={item}
            className="onb-dot"
            data-done={(index < current && !skipped.includes(item)) || undefined}
          />
        ),
      )}
    </div>
  );
}
