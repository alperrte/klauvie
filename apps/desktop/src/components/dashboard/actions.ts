// Session actions shared by the card and the detail panel. Failures are told in a toast; nothing
// here touches the agent: opening a folder or copying an id never marks anything read.
import { useCallback, useMemo } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { SessionRef, Surface } from '../../api/types';
import { getI18n, type I18n } from '../../i18n';
import { useToast } from '../ui';

export function surfaceLabel(i18n: I18n, surface: Surface): string {
  return i18n.t(`surface.${surface}`);
}

export interface SessionActions {
  openFolder: (session: SessionRef) => Promise<void>;
  copyId: (sessionId: string) => Promise<void>;
}

export function useSessionActions(): SessionActions {
  const { show } = useToast();

  const openFolder = useCallback(
    async (session: SessionRef) => {
      try {
        await api.openWorkspaceFolder(session);
      } catch (error) {
        show(errorMessage(getI18n(), toAppError(error)));
      }
    },
    [show],
  );

  const copyId = useCallback(
    async (sessionId: string) => {
      try {
        await navigator.clipboard.writeText(sessionId);
        show(getI18n().t('toast.idCopied'));
      } catch {
        show(getI18n().t('toast.copyFailed'));
      }
    },
    [show],
  );

  return useMemo(() => ({ openFolder, copyId }), [openFolder, copyId]);
}
