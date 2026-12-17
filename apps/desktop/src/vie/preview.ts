// "Try the animations" in Vie's settings (KL-014G.1 §8): the drawer asks the Dashboard's Vie to
// play one animation. Nothing else happens: no notification, no agent state, no session, receipt
// or trust record. Only a mounted desk Vie with 3D on can answer; otherwise the request is
// "unavailable" and the drawer says so.
import { useSyncExternalStore } from 'react';

/** The 19 main animations: A01–A07 and R01, then the 11 Easter eggs. */
export const VIE_MAIN_DEMOS = [
  'A01_WakeUp',
  'A02_NotificationPull',
  'A03_Celebration',
  'A04_Thinking',
  'A05_Depleted',
  'A06_Sleep',
  'A07_Idle',
  'R01_ReadyToReview',
] as const;

export const VIE_EGG_DEMOS = [
  'E01_Heart',
  'E02_SleepAccident',
  'E03_CuriousCursor',
  'E04_CatChase',
  'E05_DogChase',
  'E06_BirdChase',
  'E07_GhostTrick',
  'E08_StarPlay',
  'E09_ClickWave',
  'E10_Tickle',
  'E11_ShortFlight',
] as const;

/** The extra interactions: drag, the rebound after it, and the head pat. */
export const VIE_INTERACTION_DEMOS = [
  'I01_DragStretch',
  'I02_ReleaseRebound',
  'I03_HeadPat',
] as const;

export type VieDemo =
  | (typeof VIE_MAIN_DEMOS)[number]
  | (typeof VIE_EGG_DEMOS)[number]
  | (typeof VIE_INTERACTION_DEMOS)[number];

export const VIE_DEMOS: readonly VieDemo[] = [
  ...VIE_MAIN_DEMOS,
  ...VIE_EGG_DEMOS,
  ...VIE_INTERACTION_DEMOS,
];

/**
 * - started: Vie is playing it;
 * - busy: a notification (or the user's own drag) has Vie now;
 * - noRoom: the egg does not fit on screen at this window size;
 * - unavailable: no 3D Vie on the Dashboard (3D off, another page, still loading).
 */
export type DemoResult = 'started' | 'busy' | 'noRoom' | 'unavailable';

type Handler = (demo: VieDemo) => DemoResult;

let handler: Handler | null = null;
const listeners = new Set<() => void>();

function notify(): void {
  for (const listener of listeners) listener();
}

/** The desk Vie registers itself; the returned function unregisters it. */
export function setVieDemoHandler(next: Handler): () => void {
  handler = next;
  notify();
  return () => {
    if (handler === next) {
      handler = null;
      notify();
    }
  };
}

export function requestVieDemo(demo: VieDemo): DemoResult {
  return handler ? handler(demo) : 'unavailable';
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** True while a desk Vie can play previews. */
export function useVieDemoAvailable(): boolean {
  return useSyncExternalStore(
    subscribe,
    () => handler !== null,
    () => false,
  );
}
