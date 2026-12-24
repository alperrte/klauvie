import { useState } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { ForgetTarget } from '../../api/types';
import { useI18n } from '../../i18n';
import { useToast } from '../ui';

/** Deletes finished sessions for good and says what came of it. Ask the user first. */
export function useForget() {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const [busy, setBusy] = useState(false);
  const forget = async (target: ForgetTarget) => {
    setBusy(true);
    try {
      const outcome = await api.forgetSessions(target);
      if (!outcome.complete) show(t('history.toast.partial'));
      else if (outcome.affected > 0) show(t('history.toast.deleted', { count: outcome.affected }));
      else show(t(target.kind === 'history' ? 'history.toast.nothing' : 'history.toast.kept'));
    } catch (error) {
      show(errorMessage(i18n, toAppError(error)));
    } finally {
      setBusy(false);
    }
  };
  return { busy, forget };
}
