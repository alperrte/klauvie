// Plan limits for the UI. The backend raises the dashboard's revision whenever they change, so they
// are read again with it; there is no timer and no request to a provider here.
import { useEffect, useRef, useState } from 'react';

import { api, onUsageNotice } from './client';
import type { LimitNoticeView, Revision, UsageView } from './types';

/**
 * The stored plan limits, read again when `revision` changes (null: not yet). A failed read keeps
 * the previous values: each carries the time it was read, so an old one never looks current.
 */
export function useUsage(revision: Revision | null): UsageView | null {
  const [usage, setUsage] = useState<UsageView | null>(null);
  useEffect(() => {
    if (revision === null) return undefined;
    let active = true;
    api.usageLimits().then(
      (next) => {
        if (active) setUsage(next);
      },
      () => undefined,
    );
    return () => {
      active = false;
    };
  }, [revision]);
  return usage;
}

/** Calls `handler` for every plan limit notice while the component is mounted. */
export function useUsageNotice(handler: (notice: LimitNoticeView) => void): void {
  const latest = useRef(handler);
  useEffect(() => {
    latest.current = handler;
  }, [handler]);
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    onUsageNotice((notice) => latest.current(notice)).then(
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
