// What Vie does next, as plain functions (no Three.js, no DOM), so every rule is unit-tested.
//
// Priority (KL-014G §5): an important notification > the current pending state > opening/wake >
// user interaction > idle > Easter egg. Anything above "egg" cuts a running egg at once.
import type { SessionView } from '../api/types';
import vieData from './vieData.json';
import type { VieActivity, VieSettings } from './settings';

export const PRIORITY = {
  notification: 5,
  pending: 4,
  wake: 3,
  interaction: 2,
  idle: 1,
  egg: 0,
} as const;
export type Layer = keyof typeof PRIORITY;

/** True when `next` may replace what `current` is doing (equal priority replaces too). */
export function canInterrupt(current: Layer | null, next: Layer): boolean {
  return current === null || PRIORITY[next] >= PRIORITY[current];
}

/**
 * Whether a click, pet or drag may play now. Only a notification is never interrupted. A pending
 * wait is Vie's base pose, not a lock: the gesture plays and Vie goes back to waiting. (A
 * session whose question was answered in the terminal can stay "waiting" for a long time; Vie must
 * not stop answering the user because of it.)
 */
export function mayInteractOver(layer: Layer | null): boolean {
  return layer !== 'notification';
}

/** Dashboard mood (DASHBOARD §14). */
export type Mood = 'pending' | 'sleep' | 'idle';

/** No event from a live session for this long puts Vie to sleep. */
export const SLEEP_AFTER_MS = 30 * 60_000;

/**
 * - a live (LiveVerified, not ended) session waits for the user (P1): pending;
 * - no live session, or none has sent anything for 30 minutes: sleep;
 * - otherwise idle.
 * A last-known session from an earlier run never wakes Vie: Vie never claims a current wait.
 */
export function dashboardMood(sessions: readonly SessionView[], now: number): Mood {
  const live = sessions.filter((s) => s.freshness === 'liveVerified' && s.lifecycle !== 'ended');
  if (live.some((s) => s.state.kind === 'needsAttention')) return 'pending';
  if (live.length === 0) return 'sleep';
  const last = Math.max(...live.map((s) => s.lastSeenAt));
  return now - last >= SLEEP_AFTER_MS ? 'sleep' : 'idle';
}

export type Rng = () => number;

/** Effective motion rules: reduced motion beats activity (VIE_SETTINGS §4). */
export interface MotionRules {
  reduced: boolean;
  idles: boolean;
  eggs: boolean;
  cursor: boolean;
}

export function motionRules(settings: VieSettings, systemReduced: boolean): MotionRules {
  const reduced = settings.reducedMotion || systemReduced;
  return {
    reduced,
    idles: !reduced && settings.activity !== 'quiet',
    // Quiet keeps important-event animation only; no random fun.
    eggs: !reduced && settings.easterEggs && settings.activity !== 'quiet',
    cursor: !reduced && settings.mouseTracking,
  };
}

/** Pause before the next idle gesture (ms). Long and random: Vie is mostly still (0 FPS). */
export function idleDelayMs(activity: VieActivity, rng: Rng): number {
  const [min, max] = activity === 'playful' ? [12_000, 30_000] : [25_000, 60_000];
  return Math.round(min + (max - min) * rng());
}

/**
 * Pause before the next automatic Easter egg (ms), or null when eggs never start on their own
 * (quiet). Random, never a strict period: balanced about every 5–10 minutes, playful 2–5.
 */
export function eggDelayMs(activity: VieActivity, rng: Rng): number | null {
  if (activity === 'quiet') return null;
  const [min, max] = activity === 'playful' ? [2 * 60_000, 5 * 60_000] : [5 * 60_000, 10 * 60_000];
  return Math.round(min + (max - min) * rng());
}

/** When the moment is not right for an egg (busy, no room), it tries again after 30–60 s. */
export function eggRetryMs(rng: Rng): number {
  return Math.round(30_000 + 30_000 * rng());
}

/**
 * A pending wait older than this no longer holds eggs back: a question answered in the terminal
 * without a closing event must not block them forever. Fresh notifications still win.
 */
export const PENDING_EGG_AFTER_MS = 4 * 60_000;

export const IDLE_CLIPS = [
  'A07_Idle_Blink',
  'A07_Idle_Float',
  'A07_Idle_Tilt',
  'A07_Idle_Paw',
  'A07_Idle_Look',
] as const;

/** Eggs that may play on their own while Vie is awake and idle (E09/E10 answer clicks only). */
export const RANDOM_EGGS = [
  'E01_Heart',
  'E03_CuriousCursor',
  'E04_CatChase',
  'E05_DogChase',
  'E06_BirdChase',
  'E07_GhostTrick',
  'E08_StarPlay',
  'E11_ShortFlight',
] as const;
/** The one egg that starts from the sleep pose. */
export const SLEEP_EGG = 'E02_SleepAccident';

export function pick<T>(items: readonly T[], rng: Rng, avoid?: T): T | undefined {
  const pool = items.length > 1 && avoid !== undefined ? items.filter((i) => i !== avoid) : items;
  return pool[Math.min(pool.length - 1, Math.floor(rng() * pool.length))];
}

/**
 * Picks an egg for an idle slot among `fits` (those whose space is free on screen right now),
 * never the one that played last.
 */
export function pickEgg(fits: readonly string[], rng: Rng, last?: string): string | undefined {
  return fits.length === 0 ? undefined : pick(fits, rng, last);
}

/** Clip names by role. */
export const CLIPS = {
  rest: 'REST',
  wakeUp: 'A01_WakeUp',
  pullIn: 'A02_NotificationPull_In',
  pullHold: 'A02_NotificationPull_Hold',
  pullOut: 'A02_NotificationPull_Out',
  thinkIn: 'A04_Thinking_In',
  thinkHold: 'A04_Thinking_Hold',
  thinkOut: 'A04_Thinking_Out',
  sleepIn: 'A06_Sleep_In',
  sleepHold: 'A06_Sleep_Breath',
  wake: 'A06_Wake',
  review: 'R01_ReadyToReview',
  talk: 'EXP_Speaking',
  wave: 'E09_ClickWave',
  tickle: 'E10_Tickle',
  drag: 'I01_DragStretch',
  release: 'I02_ReleaseRebound',
  pat: 'I03_HeadPat',
} as const;

interface ClipInfo {
  kind: string;
  frames: number;
  voice: number | null;
}
const CLIP_INFO = vieData.clips as unknown as Record<string, ClipInfo>;

/** Seconds from the clip's start to its voice line, when the clip has one. */
export function voiceCue(clip: string): number | undefined {
  return CLIP_INFO[clip]?.voice ?? undefined;
}

export function clipSeconds(clip: string): number {
  const info = CLIP_INFO[clip];
  return info ? info.frames / vieData.fps : 0;
}

/** Which animation a notification gets: permission thinks (A04), review is R01, the rest pull (A02). */
export type NoticeKind = 'question' | 'permission' | 'otherAttention' | 'readyToReview';

export function noticeEntry(kind: NoticeKind): { enter: string; hold?: string; exit?: string } {
  switch (kind) {
    case 'permission':
      return { enter: CLIPS.thinkIn, hold: CLIPS.thinkHold, exit: CLIPS.thinkOut };
    case 'readyToReview':
      // Stop is not success: R01 is a calm "have a look", never A03's celebration.
      return { enter: CLIPS.review };
    default:
      return { enter: CLIPS.pullIn, hold: CLIPS.pullHold, exit: CLIPS.pullOut };
  }
}

/**
 * Clips that never start on their own: A03 (celebration) and A05 (depleted) have no event that
 * Klauvie can verify, so nothing in the app maps to them.
 */
export const NEVER_AUTOMATIC = ['A03_Celebration', 'A05_Depleted'] as const;

/**
 * A hold loops this long, then finishes its current cycle and rests on the cycle's seam pose
 * (0 FPS) until something changes. It never freezes mid-motion.
 */
export const HOLD_LOOP_MS = 6_000;
/** While frozen in a hold, it breathes again this often. */
export const HOLD_REPLAY_MS = 45_000;
