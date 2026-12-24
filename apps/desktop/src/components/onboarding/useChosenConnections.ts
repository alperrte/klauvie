import { useEffect } from 'react';

import type { ConnectionStatus, ProviderId } from '../../api/types';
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

/** How often the setup looks for the first real activity while it is on screen. */
export const FOLLOW_POLL_MS = 3000;

/** States that a real event can still change; the others need the user first. */
const LISTENING: ReadonlySet<ConnectionStatus> = new Set([
  'undetermined',
  'waitingForActivity',
  'approvalNeeded',
  'connected',
]);

/** In place, and no real event has come through it since Klauvie was opened. */
export const awaitsActivity = ({ state, main }: ProviderGroup) =>
  LISTENING.has(state) && main?.candidate?.liveVerified === false;

/**
 * Keeps the state fresh on the screens that wait for something the user does elsewhere: when the
 * user comes back, and in between while a first real event is still missing.
 */
export function useFollowed({ groups, trust }: ChosenConnections): void {
  const { reload } = trust;
  const waiting = groups?.some(awaitsActivity) ?? false;

  useEffect(() => {
    const onFocus = () => void reload();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [reload]);

  useEffect(() => {
    if (!waiting) return;
    const timer = window.setInterval(() => {
      if (!document.hidden) void reload();
    }, FOLLOW_POLL_MS);
    return () => window.clearInterval(timer);
  }, [waiting, reload]);
}

export const isConnected = ({ state }: ProviderGroup) => state === 'connected';

/** Connected, and a real session has reached Klauvie through it since Klauvie was opened. */
export function isLive({ state, main, others }: ProviderGroup): boolean {
  return (
    state === 'connected' &&
    [main, ...others].some((entry) => entry?.state === 'connected' && entry.candidate?.liveVerified)
  );
}
