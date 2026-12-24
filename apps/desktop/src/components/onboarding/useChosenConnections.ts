import { useEffect } from 'react';

import type { ProviderId } from '../../api/types';
import { providerGroups, type ProviderGroup } from '../integrations/connection';
import { useTrust, type TrustState } from '../integrations/useTrust';
import { useProviderChoice } from './providerChoice';

export interface ChosenConnections {
  chosen: readonly ProviderId[];
  /** One per chosen tool, with the state Rust gave it. Null until it could be read. */
  groups: readonly ProviderGroup[] | null;
  trust: TrustState;
  /** The state could not be read: nothing may be said about a connection. */
  unreadable: boolean;
}

/** The connections of the tools the user picked in the setup. */
export function useChosenConnections(): ChosenConnections {
  const chosen = useProviderChoice() ?? [];
  const trust = useTrust();
  const view = trust.trust;
  const failure = trust.error?.kind;
  const unreadable = trust.error !== null || (view?.loadFailed ?? false);

  useEffect(() => {
    // The kind only: no path, no payload.
    if (failure) console.error(`Klauvie could not read the connections: ${failure}`);
  }, [failure]);

  const groups =
    view && !unreadable
      ? providerGroups(view).filter(({ provider }) => chosen.includes(provider))
      : null;
  return { chosen, groups, trust, unreadable };
}

export const isConnected = ({ state }: ProviderGroup) => state === 'connected';

/** Connected, and a real session has reached Klauvie through it since Klauvie was opened. */
export function isLive({ state, main, others }: ProviderGroup): boolean {
  return (
    state === 'connected' &&
    [main, ...others].some((entry) => entry?.state === 'connected' && entry.candidate?.liveVerified)
  );
}
