// What Vie does next, as plain functions (no Three.js, no DOM), so every rule is unit-tested.
//
// Priority (KL-014G.2 §7): an important notification > the current pending state > opening/wake >
// user interaction (click, pet, drag) > following the cursor > Easter egg > idle gesture. Anything
// above "egg" cuts a running egg at once.
import type { PopupKind, SessionView } from '../api/types';
import vieData from './vieData.json';
import type { VieActivity, VieSettings } from './settings';

export const PRIORITY = {
  notification: 6,
  pending: 5,
  wake: 4,
  interaction: 3,
  cursor: 2,
  egg: 1,
  idle: 0,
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
export const SLEEP_AFTER_MS = 5 * 60_000;

/**
 * - a live (LiveVerified, not ended) session waits for the user (P1): pending;
 * - no live session, or none has sent anything for 5 minutes: sleep;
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
  /** Eyes and body follow the pointer. */
  cursor: boolean;
  /** Vie may also fly a little toward a pointer that rests near it. */
  approach: boolean;
}

export function motionRules(settings: VieSettings, systemReduced: boolean): MotionRules {
  const reduced = settings.reducedMotion || systemReduced;
  return {
    reduced,
    idles: !reduced,
    // Quiet keeps important-event animation, a blink and a breath; no random fun.
    eggs: !reduced && settings.easterEggs && settings.activity !== 'quiet',
    cursor: !reduced && settings.mouseTracking,
    approach: !reduced && settings.mouseTracking && settings.activity !== 'quiet',
  };
}

/**
 * Idle gestures, each on its own random clock (KL-014G.2 §7): a blink every 3–7 s, a double blink
 * every 20–40 s, a breath every 8–15 s, a little bob every 15–30 s and a head tilt every 30–60 s.
 * Between them nothing is drawn (0 FPS).
 */
export type IdleKind = 'blink' | 'doubleBlink' | 'breath' | 'bob' | 'tilt';

export const IDLE_TIMINGS: Readonly<Record<IdleKind, readonly [number, number]>> = {
  blink: [3_000, 7_000],
  doubleBlink: [20_000, 40_000],
  breath: [8_000, 15_000],
  bob: [15_000, 30_000],
  tilt: [30_000, 60_000],
};

export const IDLE_KINDS = Object.keys(IDLE_TIMINGS) as IdleKind[];

/** The clip of an idle gesture; a breath is drawn by the director itself (no clip). */
export const IDLE_KIND_CLIP: Readonly<Record<IdleKind, string | null>> = {
  blink: 'A07_Idle_Blink',
  doubleBlink: 'A07_Idle_Blink',
  breath: null,
  bob: 'A07_Idle_Float',
  tilt: 'A07_Idle_Tilt',
};

const QUIET_IDLE_KINDS: readonly IdleKind[] = ['blink', 'breath'];

/** The gestures an activity level has: quiet only blinks and breathes. */
export function idleKinds(activity: VieActivity): readonly IdleKind[] {
  return activity === 'quiet' ? QUIET_IDLE_KINDS : IDLE_KINDS;
}

/** Pause until the next gesture of this kind (ms). Playful stays in the livelier half. */
export function idleGapMs(kind: IdleKind, activity: VieActivity, rng: Rng): number {
  const [min, max] = IDLE_TIMINGS[kind];
  const span = activity === 'playful' ? (max - min) / 2 : max - min;
  return Math.round(min + span * rng());
}

/** The gesture among `kinds` that is due first (ties go to the earlier one). */
export function nextIdle(
  due: Readonly<Record<IdleKind, number>>,
  kinds: readonly IdleKind[],
): IdleKind {
  return kinds.reduce((best, kind) => (due[kind] < due[best] ? kind : best));
}

/**
 * Pause before the next automatic Easter egg (ms), or null when eggs never start on their own
 * (quiet). Random, never a strict period: balanced every 60–120 seconds, playful every 30–60.
 */
export function eggDelayMs(activity: VieActivity, rng: Rng): number | null {
  if (activity === 'quiet') return null;
  const [min, max] = activity === 'playful' ? [30_000, 60_000] : [60_000, 120_000];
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

/** Gestures whose last frame is the REST pose (measured in the model: at most 0.002 rad away). */
export const ENDS_AT_REST: ReadonlySet<string> = new Set([...IDLE_CLIPS, 'A04_Thinking_Out']);

/**
 * Eggs that may play on their own while Vie is awake and idle. E09/E10 answer clicks only; E03
 * (the curious cursor) is a preview only: following the cursor is its own staged behaviour.
 */
export const RANDOM_EGGS = [
  'E01_Heart',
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
  depleted: 'A05_Depleted',
  talk: 'EXP_Speaking',
  wave: 'E09_ClickWave',
  celebrate: 'A03_Celebration',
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

/**
 * Which animation a notification gets: permission thinks (A04), review is R01, a used-up plan limit
 * is A05, a limit that started again is R01, the rest pull (A02).
 */
export function noticeEntry(kind: PopupKind): { enter: string; hold?: string; exit?: string } {
  switch (kind) {
    case 'permission':
      return { enter: CLIPS.thinkIn, hold: CLIPS.thinkHold, exit: CLIPS.thinkOut };
    case 'readyToReview':
      // Stop is not success: R01 is a calm "have a look", never A03's celebration.
      return { enter: CLIPS.review };
    case 'limitReached':
      return { enter: CLIPS.depleted };
    case 'limitRenewed':
      return { enter: CLIPS.review };
    default:
      return { enter: CLIPS.pullIn, hold: CLIPS.pullHold, exit: CLIPS.pullOut };
  }
}

/**
 * Clips that no session or notification ever starts: Klauvie cannot verify that a task succeeded.
 * A03 (celebration) plays in a preview, and on the first setup's last step when a connection was
 * verified by a real event in this run.
 */
export const NEVER_AUTOMATIC = [CLIPS.celebrate] as const;

/**
 * A hold loops this long, then finishes its current cycle and rests on the cycle's seam pose
 * (0 FPS) until something changes. It never freezes mid-motion.
 */
export const HOLD_LOOP_MS = 6_000;
/** While frozen in a hold, it breathes again this often. */
export const HOLD_REPLAY_MS = 45_000;

/**
 * Following the cursor, in stages (KL-014G.2 §7), only with cursor tracking on and only for the
 * pointer inside this window. The position is used for the current frame and never kept.
 * - eyes: the gaze eases toward the pointer (the renderer settles it in about 200 ms);
 * - within CURSOR_NEAR_PX of Vie, the head and body turn toward it in about CURSOR_TURN_MS;
 * - once it has rested near Vie for CURSOR_DWELL_MS, a short flight toward it of at most
 *   CURSOR_FLIGHT_PX, back in about CURSOR_RETURN_MS. The next one needs a new movement and
 *   CURSOR_COOLDOWN_MS; quiet has none.
 */
export const CURSOR_NEAR_PX = 180;
export const CURSOR_TURN_MS = 400;
export const CURSOR_DWELL_MS = 3_000;
/** A hand on the mouse is never perfectly still: less than this is not a movement. */
export const CURSOR_STILL_PX = 4;
export const CURSOR_FLIGHT_PX = 80;
/** Where the full flight does not fit, Vie tries these shares of it; less would not read as one. */
export const CURSOR_FLIGHT_SHARES: readonly number[] = [1, 0.75, 0.5, 0.35];
export const CURSOR_OUT_MS = 450;
export const CURSOR_HOLD_MS = 500;
export const CURSOR_RETURN_MS = 400;
export const CURSOR_COOLDOWN_MS = 20_000;
/** Pixels from Vie at which the eyes reach their side. */
export const GAZE_SPAN_PX = 320;
/** Largest turn of Vie's body toward the pointer (radians, about 20°). */
export const CURSOR_MAX_TURN = 0.35;

export interface Point {
  x: number;
  y: number;
}

const clampUnit = (v: number) => Math.max(-1, Math.min(1, v));

/** Eye direction for a pointer at `at`, seen from Vie's eyes at `eyes` (client pixels). */
export function cursorGaze(at: Point, eyes: Point): { x: number; y: number } {
  return {
    x: clampUnit((at.x - eyes.x) / GAZE_SPAN_PX),
    y: clampUnit((eyes.y - at.y) / GAZE_SPAN_PX),
  };
}

/** True when the pointer is close enough for Vie to turn toward it. */
export function cursorNear(at: Point, centre: Point): boolean {
  return Math.hypot(at.x - centre.x, at.y - centre.y) <= CURSOR_NEAR_PX;
}

/** Body turn toward a pointer near Vie: a share of CURSOR_MAX_TURN, by its side and distance. */
export function cursorTurn(at: Point, centre: Point): number {
  return clampUnit((at.x - centre.x) / CURSOR_NEAR_PX) * CURSOR_MAX_TURN;
}

/** The flight's offset (client pixels): toward the pointer, at most CURSOR_FLIGHT_PX long. */
export function flightOffset(at: Point, centre: Point): Point {
  const dx = at.x - centre.x;
  const dy = at.y - centre.y;
  const length = Math.hypot(dx, dy);
  if (length === 0) return { x: 0, y: 0 };
  const k = Math.min(1, CURSOR_FLIGHT_PX / length);
  return { x: dx * k, y: dy * k };
}
