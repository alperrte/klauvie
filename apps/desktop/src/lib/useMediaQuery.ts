import { useSyncExternalStore } from 'react';

/** True while the media query matches. Used where CSS alone cannot change a prop. */
export function useMediaQuery(query: string): boolean {
  return useSyncExternalStore(
    (onChange) => {
      const list = window.matchMedia(query);
      list.addEventListener('change', onChange);
      return () => list.removeEventListener('change', onChange);
    },
    () => window.matchMedia(query).matches,
  );
}

/** Sidebar becomes a 64 px rail and the header tightens below 900 px (DASHBOARD §13, D.4). */
export const NARROW_QUERY = '(max-width: 899.98px)';
