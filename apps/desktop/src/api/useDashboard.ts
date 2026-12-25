// Dashboard state: one view from the backend at a time. Every response replaces the previous one;
// the client never merges lists. A response that was requested before the one on screen is dropped.
import { useCallback, useEffect, useRef, useState } from 'react';

import { api, CommandError, onDashboardChanged, toAppError } from './client';
import type { AppError, DashboardView, ProviderFilter, SectionKind } from './types';

/** While monitoring is not settled, health changes may not raise a revision: poll instead. */
export const UNSETTLED_POLL_MS = 2000;

export interface DashboardState {
  view: DashboardView | null;
  /** When `view` was asked for (ms). It shows everything that was stored before. */
  requestedAt: number;
  /** The last load failed; the previous view (if any) stays on screen. */
  error: AppError | null;
  refresh: () => Promise<void>;
  selectProvider: (provider: ProviderFilter) => Promise<void>;
  showMore: (section: SectionKind) => Promise<void>;
}

export function isSettled(view: DashboardView): boolean {
  const { health } = view;
  return (
    health.phase === 'monitoringReady' &&
    health.ipc.kind === 'ready' &&
    health.storage === 'healthy'
  );
}

export function useDashboard(): DashboardState {
  const [{ view, requestedAt }, setShown] = useState<{
    view: DashboardView | null;
    requestedAt: number;
  }>({ view: null, requestedAt: 0 });
  const [error, setError] = useState<AppError | null>(null);
  const issued = useRef(0);
  const applied = useRef(0);
  const shown = useRef<bigint>(-1n);
  const mounted = useRef(true);

  const run = useCallback(async (request: () => Promise<DashboardView>) => {
    const ticket = ++issued.current;
    const requestedAt = Date.now();
    try {
      const next = await request();
      if (!mounted.current || ticket < applied.current) return;
      applied.current = ticket;
      shown.current = BigInt(next.revision);
      setShown({ view: next, requestedAt });
      setError(null);
    } catch (thrown) {
      if (!mounted.current || ticket < applied.current) return;
      setError(toAppError(thrown));
    }
  }, []);

  const refresh = useCallback(() => run(api.dashboard), [run]);
  const selectProvider = useCallback(
    (provider: ProviderFilter) => run(() => api.selectProvider(provider)),
    [run],
  );
  const showMore = useCallback(
    (section: SectionKind) => run(() => api.showMoreSessions(section)),
    [run],
  );

  // Subscribe before the first fetch so no change between the two is missed.
  useEffect(() => {
    mounted.current = true;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void onDashboardChanged((revision) => {
      if (BigInt(revision) > shown.current) void refresh();
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch(() => {
        // Without the event the poll below and focus refreshes keep the view current.
      })
      .finally(() => {
        if (!cancelled) void refresh();
      });
    return () => {
      cancelled = true;
      mounted.current = false;
      unlisten?.();
    };
  }, [refresh]);

  useEffect(() => {
    const onFocus = () => void refresh();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [refresh]);

  const settled = view !== null && isSettled(view);
  useEffect(() => {
    if (settled && error === null) return;
    const timer = window.setInterval(() => void refresh(), UNSETTLED_POLL_MS);
    return () => window.clearInterval(timer);
  }, [settled, error, refresh]);

  return { view, requestedAt, error, refresh, selectProvider, showMore };
}

/** True when the error means the item left the view and the list should be fetched again. */
export function isStale(error: unknown): boolean {
  const kind = error instanceof CommandError ? error.error.kind : toAppError(error).kind;
  return kind === 'notFound' || kind === 'invalidInput';
}
