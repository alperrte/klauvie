import { useI18n } from '../../i18n';
import { Button } from '../ui';
import type { OnboardingFlow } from './useOnboarding';

export interface StepActionsProps {
  flow: OnboardingFlow;
  /** Names what the main button does on this step. */
  nextLabel: string;
  skippable?: boolean;
  /** Something on this step is still missing: it can only be skipped, never counted as done. */
  unfinished?: boolean;
}

/** A step's way on, with the way back and around it where the step has one. */
export function StepActions({
  flow,
  nextLabel,
  skippable = false,
  unfinished = false,
}: StepActionsProps) {
  const { t } = useI18n();
  return (
    <div className="onb-actions">
      {flow.back ? (
        <Button variant="ghost" className="onb-back" onClick={flow.back}>
          {t('onboarding.back')}
        </Button>
      ) : null}
      <p className="onb-failed" role="status">
        {flow.failed ? t('onboarding.failed') : null}
      </p>
      {skippable && !unfinished ? (
        <Button variant="ghost" onClick={flow.skipStep}>
          {t('onboarding.skipStep')}
        </Button>
      ) : null}
      <Button
        variant="primary"
        className="onb-next"
        onClick={unfinished ? flow.skipStep : flow.next}
      >
        {unfinished ? t('onboarding.skipStep') : nextLabel}
      </Button>
    </div>
  );
}
