import { useId, useState } from 'react';

import { errorMessage, toAppError } from '../../api/client';
import { useI18n } from '../../i18n';
import { Button, useToast } from '../ui';

/** Goes through the first setup again. Only its progress starts over; nothing else is touched. */
export function RestartSetup({ onRestart }: { onRestart: () => Promise<void> }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const titleId = useId();
  const [busy, setBusy] = useState(false);
  const restart = () => {
    setBusy(true);
    onRestart().catch((thrown: unknown) => {
      setBusy(false);
      show(errorMessage(i18n, toAppError(thrown)));
    });
  };
  return (
    <section className="intg-restart" aria-labelledby={titleId}>
      <h3 id={titleId} className="intg-title">
        {t('integrations.restart.title')}
      </h3>
      <p className="intg-hint">{t('integrations.restart.body')}</p>
      <Button size="sm" className="intg-next" disabled={busy} onClick={restart}>
        {t('integrations.restart.action')}
      </Button>
    </section>
  );
}
