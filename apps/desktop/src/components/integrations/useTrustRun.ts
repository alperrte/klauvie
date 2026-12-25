import { useState } from 'react';

import { errorMessage } from '../../api/client';
import type { SetupKind, TrustView } from '../../api/types';
import { useI18n, type MessageKey } from '../../i18n';
import { useToast } from '../ui';
import type { TrustState } from './useTrust';

export const SETUP_DONE = {
  repairHooks: 'toast.repaired',
  removeHooks: 'toast.revoked',
  installStatusLine: 'toast.limitsOn',
  removeStatusLine: 'toast.limitsOff',
  installLimitsPlugin: 'toast.limitsPluginOn',
  removeLimitsPlugin: 'toast.limitsOff',
} as const satisfies Record<SetupKind, MessageKey>;

/** What the cards need to change something: one request at a time for the whole screen. */
export interface TrustRun {
  trust: TrustState;
  busy: boolean;
  /** On success it shows `done` and calls `onSuccess`; a failure is named in a toast. */
  run: (
    request: () => Promise<TrustView>,
    done?: (typeof SETUP_DONE)[SetupKind],
    onSuccess?: () => void,
  ) => void;
}

export function useTrustRun(trust: TrustState): TrustRun {
  const i18n = useI18n();
  const { show } = useToast();
  const [busy, setBusy] = useState(false);
  return {
    trust,
    busy,
    run: (request, done, onSuccess) => {
      setBusy(true);
      void trust.apply(request).then((failure) => {
        setBusy(false);
        if (failure) {
          show(errorMessage(i18n, failure));
          return;
        }
        if (done) show(i18n.t(done));
        onSuccess?.();
      });
    },
  };
}
