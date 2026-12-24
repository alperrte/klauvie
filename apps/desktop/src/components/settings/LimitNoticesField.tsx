import { useState } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import { useI18n } from '../../i18n';
import { SettingSwitch } from '../../vie/VieSettingsFields';
import { useToast } from '../ui';
import { ReadFailed } from './ReadFailed';
import { useStored } from './useStored';

const readNotices = () => api.usageLimits().then((usage) => usage.notices);

/** Whether to be told about plan limits, stored in the local database like the retention. */
export function LimitNoticesField() {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const { value, setValue, failed, retry } = useStored(readNotices);
  const [busy, setBusy] = useState(false);

  const change = (next: boolean) => {
    setBusy(true);
    api
      .setUsageNotices(next)
      .then(
        () => setValue(next),
        (error: unknown) => show(errorMessage(i18n, toAppError(error))),
      )
      .finally(() => setBusy(false));
  };

  return (
    <div className="vset-group" aria-busy={value === null && !failed}>
      <SettingSwitch
        checked={value ?? false}
        disabled={value === null || busy}
        onChange={change}
        label={t('settings.limits')}
        hint={t('settings.limitsHint')}
      />
      {failed && <ReadFailed text={t('settings.limitsFailed')} onRetry={retry} />}
    </div>
  );
}
