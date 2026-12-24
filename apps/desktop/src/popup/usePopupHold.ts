import { useCallback, useLayoutEffect, useRef } from 'react';

import { api } from '../api/client';

type Holder = 'pointer' | 'voice';

/**
 * Keeps the popup on screen while the pointer is over it or Vie is still saying its line. Neither
 * ends the other's hold. The backend's lease (`HOLD_LEASE`) is longer than any line, so one message
 * is enough, and a lost release cannot keep the popup.
 */
export function usePopupHold(
  send: (action: (id: string) => Promise<unknown>) => void,
): (holder: Holder, held: boolean) => void {
  const holders = useRef(new Set<Holder>());
  // `send` changes with the popup it speaks for: a new one starts without holds. A cleanup, because
  // it runs before the new popup's own effects may hold it.
  useLayoutEffect(() => {
    const held = holders.current;
    return () => held.clear();
  }, [send]);

  return useCallback(
    (holder, held) => {
      if (held) holders.current.add(holder);
      else holders.current.delete(holder);
      send((id) => api.popupHold(id, holders.current.size > 0));
    },
    [send],
  );
}
