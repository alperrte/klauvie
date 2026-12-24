import { useId, useState } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { Retention } from '../../api/types';
import { useI18n } from '../../i18n';
import { ConfirmDialog, useToast } from '../ui';
import { ReadFailed } from './ReadFailed';
import { useStored } from './useStored';

const RETENTIONS: readonly Retention[] = ['seven', 'thirty'];
const RETENTION_DAYS: Record<Retention, number> = { seven: 7, thirty: 30 };

/**
 * How long finished history is kept, read from and stored in the local database. Going from 30 to
 * 7 days asks first: older history goes at the next cleanup and older backups at once.
 */
export function RetentionField() {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const name = useId();
  const hintId = useId();
  const { value, setValue, failed, retry } = useStored(api.retention);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);

  const apply = (next: Retention) => {
    setBusy(true);
    api
      .setRetention(next)
      .then(
        () => {
          setValue(next);
          show(t('settings.retention.saved', { count: RETENTION_DAYS[next] }));
        },
        (error: unknown) => show(errorMessage(i18n, toAppError(error))),
      )
      .finally(() => {
        setBusy(false);
        setConfirming(false);
      });
  };
  const choose = (next: Retention) => {
    if (busy || next === value) return;
    if (value !== null && RETENTION_DAYS[next] < RETENTION_DAYS[value]) setConfirming(true);
    else apply(next);
  };

  return (
    <fieldset className="vset-group" aria-describedby={hintId} aria-busy={value === null}>
      <legend className="vset-legend">{t('settings.retention.legend')}</legend>
      <div className="vset-modes settings-two">
        {RETENTIONS.map((retention) => (
          <label key={retention} className="vset-mode">
            <input
              type="radio"
              name={name}
              value={retention}
              checked={value === retention}
              disabled={value === null || busy}
              onChange={() => choose(retention)}
            />
            <span className="vset-mode-name">{t(`settings.retention.${retention}`)}</span>
            <span className="vset-hint">{t(`settings.retention.${retention}Hint`)}</span>
          </label>
        ))}
      </div>
      <p id={hintId} className="vset-hint">
        {t('settings.retention.hint')}
      </p>
      {failed && <ReadFailed text={t('settings.retention.failed')} onRetry={retry} />}
      {confirming && (
        <ConfirmDialog
          title={t('settings.retention.confirm.title')}
          confirmLabel={t('settings.retention.confirm.action')}
          destructive
          busy={busy}
          onConfirm={() => apply('seven')}
          onCancel={() => setConfirming(false)}
        >
          <p>{t('settings.retention.confirm.body')}</p>
        </ConfirmDialog>
      )}
    </fieldset>
  );
}
