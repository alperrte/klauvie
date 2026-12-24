import { useState } from 'react';
import { Check, Copy } from 'lucide-react';

import { useI18n } from '../../i18n';
import { Button, Disclosure } from '../ui';

/** An optional message the user can send themselves. Klauvie copies it and sends nothing. */
export function TestMessage() {
  const { t } = useI18n();
  const [copied, setCopied] = useState<boolean | null>(null);
  const message = t('onboarding.test.message');

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(message);
      setCopied(true);
    } catch {
      setCopied(false); // The text stays selectable, and the status says so.
    }
  };

  return (
    <Disclosure className="onb-test" summary={t('onboarding.test.summary')}>
      <p>{t('onboarding.test.how')}</p>
      <div className="onb-test-line">
        <q>{message}</q>
        <Button icon={copied ? Check : Copy} onClick={() => void copy()}>
          {t('onboarding.test.copy')}
        </Button>
      </div>
      <p role="status">
        {copied === null ? null : t(copied ? 'onboarding.test.copied' : 'onboarding.test.failed')}
      </p>
      <p>{t('onboarding.test.cost')}</p>
    </Disclosure>
  );
}
