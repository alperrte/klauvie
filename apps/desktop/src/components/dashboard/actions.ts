// Session actions shared by the card and the detail panel. Failures are told in a toast; nothing
// here touches the agent: opening a folder or copying an id never marks anything read.
import { useCallback, useMemo } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { SessionRef, Surface } from '../../api/types';
import { useToast } from '../ui';

export const SURFACE_LABEL: Record<Surface, string> = {
  vsCodePanel: 'VS Code paneli',
  cli: 'CLI',
};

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
        show(errorMessage(toAppError(error)));
      }
    },
    [show],
  );

  const copyId = useCallback(
    async (sessionId: string) => {
      try {
        await navigator.clipboard.writeText(sessionId);
        show('Oturum kimliği kopyalandı');
      } catch {
        show('Kopyalanamadı. Yeniden dene.');
      }
    },
    [show],
  );

  return useMemo(() => ({ openFolder, copyId }), [openFolder, copyId]);
}
