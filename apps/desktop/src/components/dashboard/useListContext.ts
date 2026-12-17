import { useMemo, useState } from 'react';

import type { DashboardView, SessionView } from '../../api/types';
import type { PaperTone } from '../../lib/paper';
import { usePaperTone } from '../../lib/paperTones';
import { bestUnread, sessionIndex } from '../../lib/sessions';
import { useSessionActions } from './actions';
import type { ListContext } from './ProjectGroups';
import type { OpenSession } from './types';

/** The note tones and actions every card list of the screen shares. */
export function useListContext(
  view: DashboardView,
  now: number,
  selectedKey: string | null,
  onOpen: OpenSession,
  extra: Pick<ListContext, 'onHide' | 'onForget'>,
): { context: ListContext; renaming: SessionView | null; stopRenaming: () => void } {
  const actions = useSessionActions();
  const toneOf = usePaperTone();
  const [renaming, setRenaming] = useState<SessionView | null>(null);
  const { onHide, onForget } = extra;
  const context = useMemo<ListContext>(() => {
    const sessions = sessionIndex(view);
    const noteTones = new Map<string, PaperTone>();
    for (const [key, item] of bestUnread(view.notifications, sessions)) {
      noteTones.set(key, toneOf(item.receipt));
    }
    return {
      now,
      selectedKey,
      noteTones,
      onOpen,
      onRename: setRenaming,
      actions,
      ...(onHide ? { onHide } : {}),
      ...(onForget ? { onForget } : {}),
    };
  }, [view, now, selectedKey, onOpen, actions, toneOf, onHide, onForget]);
  return { context, renaming, stopRenaming: () => setRenaming(null) };
}
