// The popup window's state: the backend sends the complete popup every time it changes, so the
// window only shows the latest one it received. No timer, no polling; the backend decides when a
// popup ends and destroys this window.
import { useEffect, useState } from 'react';

import { api, onPopupUpdate } from '../api/client';
import type { PopupView } from '../api/types';

export function usePopup(): PopupView | null {
  const [view, setView] = useState<PopupView | null>(null);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    let updated = false;
    // Listen first, then ask: a state sent while asking is never missed. An answer that arrives
    // after a newer pushed state is older, so it is ignored.
    onPopupUpdate((next) => {
      if (!active) return;
      updated = true;
      setView(next);
    })
      .then((stop) => {
        if (!active) {
          stop();
          return undefined;
        }
        unlisten = stop;
        return api.popupCurrent();
      })
      .then((current) => {
        if (active && !updated && current) setView(current);
      })
      .catch(() => undefined);
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  return view;
}
