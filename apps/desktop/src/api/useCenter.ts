// Notification centre state (KL-011): one filtered, windowed read of the history at a time. A
// response that is no longer for the filters on screen is dropped, and the previous view stays
// until the new one arrives, so the list never flashes empty. Nothing here merges lists.
import { useCallback, useEffect, useState } from 'react';

import { CENTER_MAX, CENTER_PAGE, toInput, type CenterFilters } from '../lib/center';
import { api, toAppError } from './client';
import type {
  AppError,
  CenterFilterInput,
  CenterView,
  ChangeOutcome,
  NotificationChange,
  Revision,
} from './types';

interface Loaded {
  /** The controls this view answers. A different object means the view is out of date. */
  filters: CenterFilters;
  /** The exact filter sent, with the date preset already resolved. A bulk change reuses it. */
  input: CenterFilterInput;
  view: CenterView;
}

export interface CenterState {
  view: CenterView | null;
  /** The filter `view` was read with. */
  input: CenterFilterInput | null;
  /** How many reads have completed. A request that must see fresh data waits for this to grow. */
  loads: number;
  /** The last read failed; the previous view (if any) stays on screen. */
  error: AppError | null;
  /** The shown view answers older filters, or a window change is still loading. */
  busy: boolean;
  /** Loads another page, up to the backend's window limit. */
  grow: () => void;
  reload: () => void;
  change: (change: NotificationChange) => Promise<ChangeOutcome>;
}

/**
 * `filters` must keep its identity until a control changes (hold it in state): a new object means
 * a new query and a fresh first window. `revision` is the dashboard's, so any stored change
 * (a note arriving, a mark in the drawer) reloads the list.
 */
export function useCenter(filters: CenterFilters, revision: Revision | undefined): CenterState {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [loads, setLoads] = useState(0);
  const [error, setError] = useState<AppError | null>(null);
  const [sized, setSized] = useState<{ filters: CenterFilters; limit: number }>({
    filters,
    limit: CENTER_PAGE,
  });
  const [tick, setTick] = useState(0);
  const limit = sized.filters === filters ? sized.limit : CENTER_PAGE;

  useEffect(() => {
    let active = true;
    const input = toInput(filters, Date.now());
    api.notificationCenter({ filter: input, limit }).then(
      (view) => {
        if (!active) return;
        setLoaded({ filters, input, view });
        setLoads((count) => count + 1);
        setError(null);
      },
      (thrown: unknown) => {
        if (active) setError(toAppError(thrown));
      },
    );
    return () => {
      active = false;
    };
  }, [filters, limit, revision, tick]);

  const grow = useCallback(
    () => setSized({ filters, limit: Math.min(CENTER_MAX, limit + CENTER_PAGE) }),
    [filters, limit],
  );
  const reload = useCallback(() => setTick((value) => value + 1), []);
  const change = useCallback(
    async (request: NotificationChange) => {
      try {
        return await api.changeNotifications(request);
      } finally {
        // A failed or partial change may still have changed rows; read the truth either way.
        reload();
      }
    },
    [reload],
  );

  return {
    view: loaded?.view ?? null,
    input: loaded?.input ?? null,
    loads,
    error,
    busy: loaded === null || loaded.filters !== filters,
    grow,
    reload,
    change,
  };
}
