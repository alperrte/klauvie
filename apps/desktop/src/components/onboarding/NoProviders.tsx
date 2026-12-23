import { useI18n } from '../../i18n';
import { Button, EmptyState } from '../ui';
import type { OnboardingFlow } from './useOnboarding';

/** A step about the chosen tools, when none was chosen: the way back to the choice. */
export function NoProviders({ flow }: { flow: OnboardingFlow }) {
  const { t } = useI18n();
  return (
    <EmptyState
      title={t('onboarding.noProviders.title')}
      action={
        <Button onClick={() => flow.revisit('providers')}>
          {t('onboarding.noProviders.choose')}
        </Button>
      }
    >
      {t('onboarding.noProviders.body')}
    </EmptyState>
  );
}
