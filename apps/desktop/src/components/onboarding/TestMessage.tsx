import { Check, Copy } from 'lucide-react';

import { useI18n } from '../../i18n';
import { useCopy } from '../../lib/useCopy';
import { Button, Disclosure } from '../ui';

/** An optional message the user can send themselves. Klauvie copies it and sends nothing. */
export function TestMessage() {
  const { t } = useI18n();
  const { state, copy } = useCopy();
  const message = t('onboarding.test.message');

  return (
    <Disclosure className="onb-test" summary={t('onboarding.test.summary')}>
      <p>{t('onboarding.test.how')}</p>
      <div className="onb-test-line">
        <q>{message}</q>
        <Button icon={state === 'copied' ? Check : Copy} onClick={() => void copy(message)}>
          {t('onboarding.test.copy')}
        </Button>
      </div>
      <p role="status">
        {state === 'idle' ? null : t(`common.${state === 'copied' ? 'copied' : 'copyFailed'}`)}
      </p>
      <p>{t('onboarding.test.cost')}</p>
    </Disclosure>
  );
}
