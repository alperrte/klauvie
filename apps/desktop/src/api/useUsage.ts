// Plan limits for the UI. The backend raises the dashboard's revision whenever they change, so they
// are read again with it; there is no timer and no request to a provider here.
import { useEffect, useState } from 'react';

import { api } from './client';
import type { Revision, UsageView } from './types';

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
