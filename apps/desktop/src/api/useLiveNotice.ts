import { useEffect, useRef } from 'react';

import { onLiveNotice } from './client';
import type { PopupView } from './types';

/**
 * Calls `handler` for every live notice the backend gives the open main window, while the
 * component is mounted. A notice comes once; one shown as a desktop popup never comes here.
 */
export function useLiveNotice(handler: (notice: PopupView) => void): void {
  const latest = useRef(handler);
  useEffect(() => {
    latest.current = handler;
  }, [handler]);
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    onLiveNotice((notice) => latest.current(notice)).then(
      (stop) => {
        if (active) unlisten = stop;
        else stop();
      },
      () => undefined,
    );
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);
}
