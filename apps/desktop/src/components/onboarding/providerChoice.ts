// The providers the user picked in the first setup. A preference of this window only, kept in
// localStorage like Vie's settings: it installs, approves and connects nothing.
import { useMemo, useSyncExternalStore } from 'react';

import type { ProviderId } from '../../api/types';
import { PROVIDERS } from '../integrations/connection';

export const PROVIDER_CHOICE_KEY = 'klauvie.onboarding.providers';

const listeners = new Set<() => void>();
/** The choice of this run when the storage is full or blocked. */
let unsaved: string | null = null;

function readRaw(): string | null {
  if (unsaved !== null) return unsaved;
  try {
    return window.localStorage.getItem(PROVIDER_CHOICE_KEY);
  } catch {
    return null;
  }
}

/** Reads untrusted stored JSON. Null: nothing was picked yet, which is not "none of them". */
export function parseProviderChoice(raw: string | null): ProviderId[] | null {
  try {
    const stored: unknown = raw === null ? null : JSON.parse(raw);
    return Array.isArray(stored) ? PROVIDERS.filter((item) => stored.includes(item)) : null;
  } catch {
    return null;
  }
}

export function setProviderChoice(providers: readonly ProviderId[]): void {
  const raw = JSON.stringify(providers);
  try {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, raw);
    unsaved = null;
  } catch {
    unsaved = raw;
  }
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useProviderChoice(): ProviderId[] | null {
  const raw = useSyncExternalStore(subscribe, readRaw);
  return useMemo(() => parseProviderChoice(raw), [raw]);
}
