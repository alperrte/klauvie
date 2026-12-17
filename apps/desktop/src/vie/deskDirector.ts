// Vie on the Dashboard desk: which clip plays when, on top of the renderer's public API.
//
// The canvas is a stage behind the desk that never takes pointer input (CSS); Vie's own column
// (the "anchor") is the only hit area. An Easter egg starts only when every box it will occupy
// (Vie's and its companion's, from the manifest) lies inside the stage and the window, and Vie's
// own box touches no control, note or the speech bubble (a companion may pass behind them: the
// stage is painted under the desk's content). Vie is mostly still: between gestures nothing is
// drawn (0 FPS).
//
// Robustness (KL-014G.1): every transient clip has a one-shot watchdog, so a lost "finished"
// callback can never leave Vie in a layer that refuses input; awake Vie always rests in the neutral
// V5 REST pose (a pending wait is a short thinking gesture, not a held pose and not a lock); a hold
// never freezes mid-motion; eggs have their own timer, apart from idle gestures.
import type { CenterKind } from '../api/types';
import { CURIOUS_AIMED, CuriousPlanner } from './curious';
import {
  CLIPS,
  HOLD_LOOP_MS,
  HOLD_REPLAY_MS,
  IDLE_CLIPS,
  PENDING_EGG_AFTER_MS,
  RANDOM_EGGS,
  SLEEP_EGG,
  clipSeconds,
  eggDelayMs,
  eggRetryMs,
  idleDelayMs,
  mayInteractOver,
  noticeEntry,
  pick,
  pickEgg,
  voiceCue,
  type Layer,
  type Mood,
  type MotionRules,
  type Rng,
} from './director';
import { EGGS, EggStage, type EggBox } from './eggs';
import type { DemoResult, VieDemo } from './preview';
import type { VieActivity } from './settings';
import type { Speech, VoiceLine } from './voice';
import { deskFraming, type VieRenderer } from './VieRenderer';

/** Elements Vie's own body must never pass in front of or behind during an egg. */
export const OBSTACLES =
  'button, a[href], input, select, textarea, [role="button"], [tabindex], .desk-notes > li, [data-vie-obstacle]';

/** After a click wakes Vie, it stays awake this long even if nothing happens. */
export const AWAKE_AFTER_CLICK_MS = 2 * 60_000;
/** Clicks closer together than this count as one series (three of them tickle). */
const CLICK_SERIES_MS = 600;
/** A tickle (three quick clicks) can come again only after this pause. */
export const TICKLE_COOLDOWN_MS = 4_000;
/** A press that moves farther than this is a drag, not a click. */
const DRAG_START_PX = 6;
/** Drag reach before the rubber band stops it (metres). */
const DRAG_REACH = 0.45;
/** Seconds Vie takes to spring back after a drag. */
const SPRING_BACK_S = 0.3;
/** Stroking the head: enough side-to-side travel within this window pets Vie. */
const PET_WINDOW_MS = 900;
const PET_TRAVEL_PX = 60;
/** A notification hold lasts at least this long after the voice line ends. */
const NOTICE_LINGER_MS = 1_800;
/** A voice line that never reports its end is given up this long after its length. */
const SPEECH_GRACE_MS = 3_000;
/** Watchdog for a clip whose end never arrives: its length times this, plus the extra. */
const WATCHDOG_FACTOR = 1.5;
const WATCHDOG_EXTRA_MS = 1_000;
/** An idle slot glances at the pointer or a note this often (otherwise a small idle gesture). */
const GLANCE_CHANCE = 0.4;
const GLANCE_MS = 1_400;
/** Pixels from Vie at which a glance reaches the side of the eye. */
const GLANCE_SPAN_PX = 320;
/** A waiting session's thinking gesture (A04) holds its pose this long before it goes back to REST. */
export const PENDING_THINK_MS = 2_500;
/**
 * While a session keeps waiting, idle slots think again at most this often; the slots between are
 * ordinary idle moments (a glance, a blink), so the thought does not tick like a metronome.
 */
export const PENDING_THINK_EVERY_MS = 90_000;
/** A preview in a narrow desk plays when at least this share of Vie's sweep stays visible. */
export const PREVIEW_VIE_SHARE = 0.8;
/** …and its companion shows at least this share of its run (the rest is past the stage's edge). */
export const PREVIEW_COMPANION_SHARE = 0.3;
/** A preview of a held pose (A02, A04, A06) holds it this long before it ends. */
export const DEMO_HOLD_MS = 2_500;
/** With reduced motion a preview shows its pose this long. */
export const DEMO_POSE_MS = 2_000;

interface DemoStep {
  clip: string;
  /** Loop the clip this long instead of playing it once. */
  holdMs?: number;
}

/** The clips a preview plays, in order (eggs are played by the egg stage instead). */
function demoSteps(demo: VieDemo, idle: string): DemoStep[] {
  switch (demo) {
    case 'A01_WakeUp':
      return [{ clip: CLIPS.wakeUp }];
    case 'A02_NotificationPull':
      return [
        { clip: CLIPS.pullIn },
        { clip: CLIPS.pullHold, holdMs: DEMO_HOLD_MS },
        { clip: CLIPS.pullOut },
      ];
    case 'A04_Thinking':
      return [
        { clip: CLIPS.thinkIn },
        { clip: CLIPS.thinkHold, holdMs: DEMO_HOLD_MS },
        { clip: CLIPS.thinkOut },
      ];
    case 'A06_Sleep':
      return [
        { clip: CLIPS.sleepIn },
        { clip: CLIPS.sleepHold, holdMs: DEMO_HOLD_MS },
        { clip: CLIPS.wake },
      ];
    case 'A07_Idle':
      return [{ clip: idle }];
    case 'R01_ReadyToReview':
      return [{ clip: CLIPS.review }];
    case 'I01_DragStretch':
      return [{ clip: CLIPS.drag }, { clip: CLIPS.release }];
    case 'I02_ReleaseRebound':
      return [{ clip: CLIPS.release }];
    case 'I03_HeadPat':
      return [{ clip: CLIPS.pat }];
    default:
      // A03_Celebration, A05_Depleted: never automatic, playable here because the user asked.
      return [{ clip: demo }];
  }
}

/** The voice line a preview may speak (the same lines as the real notifications). */
function demoLine(demo: VieDemo): VoiceLine | null {
  switch (demo) {
    case 'A02_NotificationPull':
      return 'question';
    case 'A04_Thinking':
      return 'permission';
    case 'R01_ReadyToReview':
      return 'review';
    default:
      return null;
  }
}

export interface DeskInputs {
  mood: Mood;
  rules: MotionRules;
  activity: VieActivity;
}

export interface DeskHost {
  /** The canvas' container, absolutely placed over the desk. */
  stage: HTMLElement;
  /** Vie's column: framing anchor and hit area. */
  anchor: HTMLElement;
}

interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

const intersects = (a: Rect, b: Rect) =>
  a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
/** The part of a's width (or height) that lies within b, from 0 to 1. */
const widthShare = (a: Rect, b: Rect) =>
  a.right <= a.left
    ? 0
    : Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left)) / (a.right - a.left);
const heightShare = (a: Rect, b: Rect) =>
  a.bottom <= a.top
    ? 0
    : Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top)) / (a.bottom - a.top);
const inside = (a: Rect, b: Rect, slack = 1) =>
  a.left >= b.left - slack &&
  a.top >= b.top - slack &&
  a.right <= b.right + slack &&
  a.bottom <= b.bottom + slack;
const clamp1 = (v: number) => Math.max(-1, Math.min(1, v));

/** Rubber band: follows 1:1 near the start, then slows and never passes `reach`. */
export function rubberBand(d: number, reach = DRAG_REACH): number {
  return Math.sign(d) * reach * (1 - Math.exp(-Math.abs(d) / reach));
}

export class DeskDirector {
  private inputs: DeskInputs;
  private readonly eggs: EggStage;
  private readonly planner: CuriousPlanner;
  /** What runs above the mood's base pose; null = the base itself. */
  private layer: Layer | null = null;
  private lastEgg: string | undefined;
  private awakeUntil = 0;
  /** When the current pending wait began (Date.now), or null when nothing waits. */
  private pendingSince: number | null = null;
  private visible = true;
  private disposed = false;
  private timers = new Set<number>();
  private idleTimer: number | undefined;
  private eggTimer: number | undefined;
  private holdTimer: number | undefined;
  private glanceTimer: number | undefined;
  private unhooks: (() => void)[] = [];
  private speech: Speech | null = null;
  /** Bumped by every clip the director starts or cuts: a stale end or watchdog does nothing. */
  private playToken = 0;
  /** Bumped by every notification: timers of an earlier one do nothing. */
  private noticeToken = 0;
  private pointer: { x: number; y: number } | null = null;
  private press: {
    id: number;
    x: number;
    y: number;
    plane: { x: number; y: number } | null;
  } | null = null;
  private dragging = false;
  private clicks: number[] = [];
  private lastTickle = Number.NEGATIVE_INFINITY;
  private pet: { last: number; travel: number; x: number; dir: number; turns: number } | null =
    null;
  private framingKey = '';
  /** Bumped by cut(): a running preview sequence stops at its next step. */
  private demoToken = 0;
  /** When the last thinking gesture began (Date.now()), so a long wait does not think every slot. */
  private lastThinkAt = Number.NEGATIVE_INFINITY;

  constructor(
    private readonly vie: VieRenderer,
    private readonly host: DeskHost,
    inputs: DeskInputs,
    private readonly rng: Rng = Math.random,
  ) {
    this.inputs = inputs;
    this.pendingSince = inputs.mood === 'pending' ? Date.now() : null;
    this.eggs = new EggStage(vie);
    this.planner = new CuriousPlanner(vie);
    this.layout();
    this.open();
    this.scheduleEgg();
  }

  // ---------------------------------------------------------------- inputs from React

  setInputs(next: DeskInputs): void {
    const before = this.inputs;
    const moodBefore = this.mood();
    this.inputs = next;
    if (next.mood !== 'pending') this.pendingSince = null;
    else if (this.pendingSince === null) this.pendingSince = Date.now();
    if (this.disposed) return;
    const rulesChanged =
      before.rules.reduced !== next.rules.reduced ||
      before.rules.eggs !== next.rules.eggs ||
      before.rules.idles !== next.rules.idles ||
      before.rules.cursor !== next.rules.cursor;
    if (rulesChanged || before.activity !== next.activity) this.scheduleEgg();
    if (rulesChanged && this.layer !== 'notification') {
      this.cut();
      this.toBase(moodBefore);
      return;
    }
    if (before.activity !== next.activity && this.layer === null) this.scheduleIdle();
    const mood = this.mood();
    if (mood === moodBefore) return;
    // A new mood replaces an egg or an idle gesture; a notification, a wake-up or the user's own
    // gesture finishes first (each ends in toBase, which picks up the new mood).
    if (this.layer === 'notification' || this.layer === 'wake' || this.layer === 'interaction') {
      return;
    }
    this.cut();
    this.toBase(moodBefore);
  }

  /**
   * Stands Vie in the anchor box (feet on its bottom edge, about the box's height tall). A changed
   * layout ends an egg (its space was measured).
   */
  layout(): void {
    const s = this.host.stage.getBoundingClientRect();
    const a = this.host.anchor.getBoundingClientRect();
    const framing = deskFraming({
      x: a.left - s.left,
      y: a.top - s.top,
      width: a.width,
      height: a.height,
    });
    const key = `${framing.x},${framing.y},${framing.size},${Math.round(s.width)},${Math.round(s.height)}`;
    if (key === this.framingKey) return;
    const moved = this.framingKey !== '';
    this.framingKey = key;
    this.vie.setFraming(framing);
    if (moved && this.layer === 'egg') {
      this.cut();
      this.toBase();
    }
  }

  setVisible(visible: boolean): void {
    if (this.visible === visible || this.disposed) return;
    this.visible = visible;
    if (!visible) {
      this.speech?.stop();
      this.speech = null;
      this.vie.setMouthSource(null);
      this.noticeToken += 1;
      if (this.dragging) this.cancelDrag();
      this.press = null;
      this.cut();
      this.clearTimers();
      this.layer = null;
      this.vie.setActive(false);
    } else {
      this.vie.setActive(true);
      this.toBase();
      this.scheduleEgg();
    }
  }

  /**
   * A new notification. `speech` starts the reserved voice line (or is null for silence); it is
   * started at the clip's voice cue so the line lands on Vie's gesture.
   */
  notice(kind: CenterKind, speech: (() => Speech | null) | null): void {
    if (this.disposed || !this.visible) return;
    this.cut();
    this.speech?.stop();
    this.layer = 'notification';
    const token = ++this.noticeToken;
    const current = () => token === this.noticeToken && this.layer === 'notification';
    const entry = noticeEntry(kind);
    let entered = false;
    let spoken = speech === null;
    let finishing = false;
    const finish = () => {
      if (!entered || !spoken || finishing || !current()) return;
      finishing = true;
      this.later(() => {
        if (!current()) return;
        if (entry.exit && !this.inputs.rules.reduced) {
          this.play(entry.exit, () => this.toBase(), 0.2);
        } else {
          this.toBase();
        }
      }, NOTICE_LINGER_MS);
    };
    const say = () => {
      if (!current()) return;
      const line = speech?.() ?? null;
      if (!line) {
        spoken = true;
        finish();
        return;
      }
      this.speech = line;
      this.vie.setMouthSource(() => line.level());
      let over = false;
      const end = () => {
        if (over) return;
        over = true;
        if (this.speech === line) {
          this.speech = null;
          this.vie.setMouthSource(null);
        }
        spoken = true;
        finish();
      };
      void line.done.then(end, end);
      // A line whose end never arrives (a stalled audio element) cannot hold Vie forever.
      this.later(() => {
        if (over) return;
        line.stop();
        end();
      }, line.durationMs + SPEECH_GRACE_MS);
    };

    if (this.inputs.rules.reduced) {
      // A still pose, no movement; the voice (a separate setting) still speaks.
      const still = entry.hold ?? entry.enter;
      if (this.vie.hasClip(still)) {
        this.vie.showPose(still, { at: entry.hold ? 0 : clipSeconds(entry.enter) });
      }
      entered = true;
      say();
      return;
    }

    const cue = voiceCue(entry.enter) ?? 0;
    let cued = false;
    const unhook = this.vie.addStepHook(() => {
      if (cued) return;
      if (this.vie.currentClip === entry.enter && this.vie.currentTime + 1e-3 >= cue) {
        cued = true;
        say();
      }
    });
    this.unhooks.push(unhook);
    this.play(
      entry.enter,
      () => {
        if (!cued) {
          cued = true;
          say();
        }
        entered = true;
        if (entry.hold) this.hold(entry.hold);
        finish();
      },
      0.2,
    );
  }

  // ---------------------------------------------------------------- previews from the settings

  /**
   * Plays one animation the user picked under "Try the animations". It creates no notification
   * and touches no record. It never starts over a notification and a real notification cuts it
   * at once. Reduced motion shows the animation's pose instead of playing it. `speak` starts the
   * preview's voice line (null for silence: voice off, or a demo without a line).
   */
  demo(name: VieDemo, speak: ((line: VoiceLine) => Speech | null) | null = null): DemoResult {
    if (this.disposed || !this.visible) return 'unavailable';
    if (this.layer === 'notification' || this.dragging || this.press) return 'busy';
    const reduced = this.inputs.rules.reduced;
    if (name.startsWith('E') && !reduced) return this.demoEgg(name);
    const steps = demoSteps(name, pick(IDLE_CLIPS, this.rng) ?? CLIPS.rest).filter((step) =>
      this.vie.hasClip(step.clip),
    );
    if (steps.length === 0) return 'unavailable';
    this.cut();
    this.speech?.stop();
    this.layer = 'interaction';
    const token = this.demoToken;
    const current = () => token === this.demoToken && this.layer === 'interaction';
    const line = demoLine(name);
    const say = () => {
      if (!current() || !line || !speak) return;
      this.speakDemo(speak(line));
    };
    if (reduced) {
      const still = steps.find((step) => step.holdMs) ?? steps[0]!;
      const seconds = this.vie.getClip(still.clip)?.duration ?? clipSeconds(still.clip);
      this.vie.showPose(still.clip, { at: still.holdMs ? 0 : seconds / 2 });
      say();
      this.later(() => {
        if (current()) this.toBase();
      }, DEMO_POSE_MS);
      return 'started';
    }
    const cue = voiceCue(steps[0]!.clip);
    if (line && speak) {
      let cued = false;
      const first = steps[0]!.clip;
      const unhook = this.vie.addStepHook(() => {
        if (cued) return;
        if (this.vie.currentClip === first && this.vie.currentTime + 1e-3 >= (cue ?? 0)) {
          cued = true;
          say();
        }
      });
      this.unhooks.push(unhook);
    }
    const run = (index: number) => {
      if (!current()) return;
      const step = steps[index];
      if (!step) {
        this.toBase();
        return;
      }
      if (step.holdMs) {
        this.vie.play(step.clip, { loop: true, fade: 0.2 });
        this.later(() => run(index + 1), step.holdMs);
        return;
      }
      this.play(step.clip, () => run(index + 1), 0.2);
    };
    run(0);
    return 'started';
  }

  private demoEgg(name: VieDemo): DemoResult {
    if (name === 'E03_CuriousCursor') {
      const a = this.host.anchor.getBoundingClientRect();
      // The pointer when it is in the window; otherwise a spot up and to Vie's right.
      const target = this.pointer ?? { x: a.right + a.width * 1.5, y: a.top };
      void this.startCurious(target).then((started) => {
        if (started || this.disposed || this.layer !== null) return;
        const side = this.fits(name) ?? this.previewSide(name);
        if (side) this.startEgg(name, undefined, side === 'mirrored');
      });
      return 'started';
    }
    const side = this.fits(name) ?? this.previewSide(name);
    if (!side) return 'noRoom';
    this.speech?.stop();
    this.startEgg(name, undefined, side === 'mirrored');
    return 'started';
  }

  /** A preview line: mouth follows it, and a stalled line cannot keep the speaker. */
  private speakDemo(line: Speech | null): void {
    if (!line) return;
    this.speech = line;
    this.vie.setMouthSource(() => line.level());
    let over = false;
    const end = () => {
      if (over) return;
      over = true;
      if (this.speech === line) {
        this.speech = null;
        this.vie.setMouthSource(null);
      }
    };
    void line.done.then(end, end);
    this.later(() => {
      if (over) return;
      line.stop();
      end();
    }, line.durationMs + SPEECH_GRACE_MS);
  }

  // ---------------------------------------------------------------- pointer input (anchor only)

  /** The pointer anywhere in this window (never outside it), for E03 and glances. */
  trackPointer(at: { x: number; y: number } | null): void {
    this.pointer = at;
  }

  pointerDown(e: PointerEvent): void {
    if (e.button !== 0) return;
    // A press whose release never arrived (capture lost without an event) must not block input.
    if (this.press) this.pointerCancel();
    this.host.anchor.setPointerCapture?.(e.pointerId);
    this.press = {
      id: e.pointerId,
      x: e.clientX,
      y: e.clientY,
      plane: this.vie.clientToPlane(e.clientX, e.clientY),
    };
  }

  pointerMove(e: PointerEvent): void {
    const press = this.press;
    if (press && e.pointerId === press.id) {
      if (!this.dragging && Math.hypot(e.clientX - press.x, e.clientY - press.y) > DRAG_START_PX) {
        this.startDrag();
      }
      if (this.dragging) this.drag(e.clientX, e.clientY);
      return;
    }
    if (!press && e.pointerType !== 'touch') this.stroke(e.clientX, e.clientY);
  }

  pointerUp(e: PointerEvent): void {
    const press = this.press;
    if (!press || e.pointerId !== press.id) return;
    this.press = null;
    if (this.dragging) this.endDrag();
    else this.click();
  }

  pointerCancel(): void {
    this.press = null;
    if (this.dragging) this.endDrag();
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.speech?.stop();
    this.speech = null;
    this.clearTimers();
    window.clearTimeout(this.eggTimer);
    for (const off of this.unhooks) off();
    this.unhooks = [];
    this.eggs.dispose();
    this.planner.dispose();
    this.vie.setMouthSource(null);
    this.vie.setGaze(null);
  }

  /** For tests and the measurement page. */
  get state(): { layer: Layer | null; egg: string | null; clip: string | null } {
    return { layer: this.layer, egg: this.eggs.playing, clip: this.vie.currentClip };
  }

  // ---------------------------------------------------------------- moods and base poses

  private mood(): Mood {
    const mood = this.inputs.mood;
    return mood === 'sleep' && Date.now() < this.awakeUntil ? 'idle' : mood;
  }

  /**
   * Opening: a silent wake-up (A01), or a moment of thought (A04) when a session already waits;
   * neither while asleep or with reduced motion.
   */
  private open(): void {
    const mood = this.mood();
    if (mood === 'pending' && !this.inputs.rules.reduced) {
      this.think();
      return;
    }
    if (this.inputs.rules.reduced || mood !== 'idle' || !this.vie.hasClip(CLIPS.wakeUp)) {
      this.toBase();
      return;
    }
    this.layer = 'wake';
    this.play(CLIPS.wakeUp, () => this.toBase(), 0);
  }

  /**
   * Back to the mood's pose. `from` is the mood shown before, for the right transition. Awake
   * (idle or waiting) Vie always comes back to the neutral V5 REST pose, never to the last frame of
   * a clip: a wait shows as a short thinking gesture (A04, see `think`) that ends in REST, not as
   * a held thinking pose. Only sleep has a pose of its own (A06).
   */
  private toBase(from?: Mood): void {
    if (this.disposed) return;
    this.layer = null;
    this.playToken += 1;
    window.clearTimeout(this.idleTimer);
    this.endGlance();
    const mood = this.mood();
    const clip = this.vie.currentClip;
    if (this.inputs.rules.reduced) {
      this.clearHold();
      const still = mood === 'sleep' ? CLIPS.sleepHold : CLIPS.rest;
      if (this.vie.hasClip(still)) this.vie.showPose(still, { fade: 0 });
      return;
    }
    if (!this.visible) return;
    // Already in the sleep hold: keep it (a hold whose timers were cleared breathes again).
    if (mood === 'sleep' && clip === CLIPS.sleepHold) {
      if (this.holdTimer === undefined) this.hold(CLIPS.sleepHold);
      this.scheduleIdle();
      return;
    }
    this.clearHold();
    switch (mood) {
      case 'sleep':
        this.play(CLIPS.sleepIn, () => {
          if (this.mood() === 'sleep') this.hold(CLIPS.sleepHold);
          else this.toBase('sleep');
        });
        this.scheduleIdle();
        break;
      default:
        if (from === 'sleep' || clip === CLIPS.sleepHold || clip === CLIPS.sleepIn) {
          this.layer = 'wake';
          this.play(CLIPS.wake, () => this.toBase());
          break;
        }
        if (clip === CLIPS.thinkHold || clip === CLIPS.thinkIn) {
          this.layer = 'wake';
          this.play(CLIPS.thinkOut, () => this.toBase());
          break;
        }
        // A wait that has just begun gets one thinking gesture; after that it is REST like idle.
        if (mood === 'pending' && from !== undefined && from !== 'pending') {
          this.think();
          break;
        }
        this.vie.showPose(CLIPS.rest, { fade: 0.25 });
        this.scheduleIdle();
    }
  }

  /**
   * A session waits for the user: Vie thinks for a moment (A04 in, a short hold, out) and comes back
   * to REST. The paw-on-cheek pose is a gesture, never a resting pose; the notes and the bubble say
   * that something waits. A click, a notification or a mood change cuts it like any gesture.
   */
  private think(): void {
    if (!this.vie.hasClip(CLIPS.thinkIn) || !this.vie.hasClip(CLIPS.thinkHold)) {
      this.vie.showPose(CLIPS.rest, { fade: 0.25 });
      this.scheduleIdle();
      return;
    }
    this.layer = 'pending';
    this.lastThinkAt = Date.now();
    this.play(CLIPS.thinkIn, () => {
      if (this.layer !== 'pending') return;
      const token = this.playToken;
      this.vie.play(CLIPS.thinkHold, { loop: true, fade: 0.2 });
      this.later(() => {
        if (token !== this.playToken || this.layer !== 'pending') return;
        this.play(CLIPS.thinkOut, () => this.toBase());
      }, PENDING_THINK_MS);
    });
  }

  /**
   * Loops a hold for a while, then lets the running cycle finish so it rests on the loop's seam
   * pose (0 FPS) instead of freezing mid-motion; it breathes again now and then.
   */
  private hold(clip: string): void {
    this.clearHold();
    if (!this.vie.hasClip(clip)) return;
    if (this.vie.currentClip === clip) this.vie.resume(true);
    else this.vie.play(clip, { loop: true, fade: 0.2 });
    this.holdTimer = window.setTimeout(() => {
      if (this.vie.currentClip !== clip) return;
      this.vie.resume(false);
      this.holdTimer = window.setTimeout(() => {
        if (this.vie.currentClip === clip && this.layer !== 'egg') this.hold(clip);
      }, HOLD_REPLAY_MS);
    }, HOLD_LOOP_MS);
  }

  // ---------------------------------------------------------------- idle gestures and glances

  private scheduleIdle(): void {
    window.clearTimeout(this.idleTimer);
    const { rules, activity } = this.inputs;
    if (this.disposed || !this.visible || rules.reduced || !rules.idles) return;
    this.idleTimer = window.setTimeout(() => this.idleSlot(), idleDelayMs(activity, this.rng));
  }

  /** A small idle moment: a glance at the user or a note, or a short idle gesture. */
  private idleSlot(): void {
    if (this.disposed || !this.visible) return;
    if (this.layer !== null || this.press || this.dragging) {
      this.scheduleIdle();
      return;
    }
    const mood = this.mood();
    if (mood !== 'sleep' && this.inputs.rules.idles) {
      if (this.rng() < GLANCE_CHANCE && this.glance()) {
        this.scheduleIdle();
        return;
      }
      // While a session waits, now and then the gesture is a moment of thought (at most once per
      // PENDING_THINK_EVERY_MS); the other slots are ordinary idle clips.
      if (mood === 'pending' && Date.now() - this.lastThinkAt >= PENDING_THINK_EVERY_MS) {
        this.think();
        return;
      }
      const clip = pick(IDLE_CLIPS, this.rng);
      if (clip && this.vie.hasClip(clip)) {
        this.layer = 'idle';
        this.play(clip, () => this.toBase(), 0.2);
        return;
      }
    }
    // Asleep: the hold breathes on its own timer; only the next slot is planned.
    this.scheduleIdle();
  }

  /**
   * Vie's eyes go to the pointer (when cursor tracking is on and the pointer is in the window) or
   * to one of the notes, then come back. Only the gaze moves: a few frames, then 0 FPS again.
   */
  private glance(): boolean {
    const a = this.host.anchor.getBoundingClientRect();
    const cx = a.left + a.width / 2;
    const cy = a.top + a.height * 0.4;
    let at: { x: number; y: number } | null =
      this.inputs.rules.cursor && this.pointer ? this.pointer : null;
    if (!at) {
      const notes = [...document.querySelectorAll('.desk-notes > li')].filter(
        (el) => el.getBoundingClientRect().width > 0,
      );
      const note = pick(notes, this.rng);
      if (note) {
        const r = note.getBoundingClientRect();
        at = { x: r.left + r.width / 2, y: r.top + r.height / 2 };
      }
    }
    if (!at) return false;
    this.vie.setGaze({
      x: clamp1((at.x - cx) / GLANCE_SPAN_PX),
      y: clamp1((cy - at.y) / GLANCE_SPAN_PX),
    });
    window.clearTimeout(this.glanceTimer);
    this.glanceTimer = window.setTimeout(() => this.endGlance(), GLANCE_MS);
    return true;
  }

  private endGlance(): void {
    if (this.glanceTimer === undefined) return;
    window.clearTimeout(this.glanceTimer);
    this.glanceTimer = undefined;
    this.vie.setGaze(null);
  }

  // ---------------------------------------------------------------- Easter eggs (own timer)

  /** Plans the next automatic egg: `delay` ms from now, or the activity's random pause. */
  private scheduleEgg(delay?: number): void {
    window.clearTimeout(this.eggTimer);
    this.eggTimer = undefined;
    const { rules, activity } = this.inputs;
    if (this.disposed || !this.visible || rules.reduced || !rules.eggs) return;
    const ms = delay ?? eggDelayMs(activity, this.rng);
    if (ms === null) return;
    this.eggTimer = window.setTimeout(() => void this.eggSlot(), ms);
  }

  /**
   * The egg timer fired. A safe moment plays an egg that fits; anything else (a notification,
   * the user's own gesture, a fresh wait, no room) tries again in 30–60 s. An old pending wait
   * does not hold eggs back forever.
   */
  private async eggSlot(): Promise<void> {
    this.eggTimer = undefined;
    if (this.disposed || !this.visible) return;
    const retry = () => this.scheduleEgg(eggRetryMs(this.rng));
    const mood = this.mood();
    const freshWait =
      mood === 'pending' &&
      (this.pendingSince === null || Date.now() - this.pendingSince < PENDING_EGG_AFTER_MS);
    const busy =
      (this.layer !== null && this.layer !== 'idle') ||
      this.press !== null ||
      this.dragging ||
      this.speech !== null;
    if (busy || freshWait) {
      retry();
      return;
    }
    try {
      const started = await this.startRandomEgg(mood);
      if (started) this.scheduleEgg();
      else retry();
    } catch (error) {
      console.error('Vie: an Easter egg could not start', error);
      if (this.layer === 'egg') this.toBase();
      retry();
    }
  }

  private async startRandomEgg(mood: Mood): Promise<boolean> {
    if (mood === 'sleep') {
      const side = this.fits(SLEEP_EGG);
      if (!side) return false;
      this.startEgg(SLEEP_EGG, undefined, side === 'mirrored');
      return true;
    }
    const { rules } = this.inputs;
    const sides = new Map<string, EggSide>();
    for (const name of RANDOM_EGGS) {
      if (name === 'E03_CuriousCursor') continue;
      const side = this.fits(name);
      if (side) sides.set(name, side);
    }
    const candidates = RANDOM_EGGS.filter((name) =>
      name === 'E03_CuriousCursor' ? rules.cursor && this.pointer !== null : sides.has(name),
    );
    const name = pickEgg(candidates, this.rng, this.lastEgg);
    if (!name) return false;
    if (name !== 'E03_CuriousCursor') {
      this.startEgg(name, undefined, sides.get(name) === 'mirrored');
      return true;
    }
    if (await this.startCurious()) return true;
    if (this.disposed || this.layer !== null) return false;
    const other = pickEgg(
      candidates.filter((n) => n !== 'E03_CuriousCursor'),
      this.rng,
      this.lastEgg,
    );
    if (!other) return false;
    this.startEgg(other, undefined, sides.get(other) === 'mirrored');
    return true;
  }

  /** Plays an egg (automatic, or a preview from the settings drawer). */
  private startEgg(name: string, clip?: string, mirrored = false): void {
    if (this.layer !== 'egg') this.cut();
    this.layer = 'egg';
    const token = ++this.playToken;
    this.lastEgg = name.startsWith('E03') ? 'E03_CuriousCursor' : name;
    const back = () => {
      if (token === this.playToken && this.layer === 'egg') this.toBase();
    };
    void this.eggs
      .play(name, {
        ...(clip ? { clip } : {}),
        fade: 0.2,
        mirror: mirrored,
        onEnd: (why) => {
          if (why === 'ended' || why === 'failed') back();
        },
      })
      .then(
        (started) => {
          if (!started) {
            back();
            return;
          }
          // Watchdog: an egg whose end never arrives is cut and Vie goes back to its base.
          const seconds = this.vie.getClip(clip ?? name)?.duration ?? clipSeconds(name);
          this.later(
            () => {
              if (token !== this.playToken || this.layer !== 'egg') return;
              console.warn(`Vie: egg ${name} did not end; returning to rest`);
              this.eggs.stop('interrupted');
              this.toBase();
            },
            seconds * 1000 * WATCHDOG_FACTOR + WATCHDOG_EXTRA_MS,
          );
        },
        (error: unknown) => {
          console.error(`Vie: egg ${name} failed`, error);
          back();
        },
      );
  }

  private async startCurious(at: { x: number; y: number } | null = this.pointer): Promise<boolean> {
    const point = at ? this.vie.clientToPlane(at.x, at.y) : null;
    if (!point) return false;
    this.cut();
    this.layer = 'egg';
    const token = this.playToken;
    let plan: Awaited<ReturnType<CuriousPlanner['plan']>> = null;
    try {
      plan = await this.planner.plan(point);
    } catch (error) {
      console.error('Vie: the curious-cursor plan failed', error);
    }
    // Something else took over meanwhile (a notification, a click): leave Vie to it.
    if (this.disposed || token !== this.playToken || this.layer !== 'egg') return false;
    const box = EGGS['E03_CuriousCursor']?.box;
    if (!plan?.clip || !box || !this.boxesFit([mirror(box, plan.aim.side)], null)) {
      this.layer = null;
      return false;
    }
    this.startEgg('E03_CuriousCursor', CURIOUS_AIMED);
    return true;
  }

  /**
   * The side on which every box of the egg is free on screen right now: as authored, or mirrored
   * around Vie's root (a chase that needs room on the right can run on the left). Null when neither.
   */
  private fits(name: string): EggSide | null {
    const spec = EGGS[name];
    if (!spec || !this.vie.hasClip(name)) return null;
    const companion = spec.companion ?? null;
    if (this.boxesFit([spec.box], companion)) return 'normal';
    if (this.boxesFit([flip(spec.box)], companion && flip(companion))) return 'mirrored';
    return null;
  }

  /**
   * A preview asked for in the settings drawer, where the desk is narrow: the side on which most
   * of Vie stays visible (at least PREVIEW_VIE_SHARE of the area its boxes sweep) while its
   * companion keeps its full height on the stage and shows at least PREVIEW_COMPANION_SHARE of its
   * run (it enters or leaves past the stage's edge). Notes and the bubble are not obstacles here:
   * the stage paints under them and takes no input, so nothing is covered or blocked. Automatic
   * eggs never use this; they play only where everything fits (fits).
   */
  private previewSide(name: string): EggSide | null {
    const spec = EGGS[name];
    if (!spec || !this.vie.hasClip(name)) return null;
    const s = this.host.stage.getBoundingClientRect();
    const area: Rect = {
      left: Math.max(s.left, 0),
      top: Math.max(s.top, 0),
      right: Math.min(s.right, window.innerWidth),
      bottom: Math.min(s.bottom, window.innerHeight),
    };
    let best: EggSide | null = null;
    let bestShare = PREVIEW_VIE_SHARE - 1e-6;
    for (const side of ['normal', 'mirrored'] as const) {
      const turn = (box: EggBox) => (side === 'mirrored' ? flip(box) : box);
      const vie = this.boxRect(turn(spec.box));
      if (!vie) continue;
      if (spec.companion) {
        const companion = this.boxRect(turn(spec.companion));
        if (!companion) continue;
        const tall = companion.top >= area.top - 1 && companion.bottom <= area.bottom + 1;
        if (!tall || widthShare(companion, area) < PREVIEW_COMPANION_SHARE) continue;
      }
      const share = widthShare(vie, area) * heightShare(vie, area);
      if (share > bestShare) {
        best = side;
        bestShare = share;
      }
    }
    return best;
  }

  /**
   * Vie's boxes must stay inside the stage and the window and clear of every control, note and
   * the bubble. A companion must stay inside the stage and the window only: the stage is painted
   * under the desk's content and takes no input, so it passes behind them without covering them.
   */
  private boxesFit(vieBoxes: readonly EggBox[], companion: EggBox | null): boolean {
    const stage = this.host.stage.getBoundingClientRect();
    const view: Rect = { left: 0, top: 0, right: window.innerWidth, bottom: window.innerHeight };
    const rects: Rect[] = [];
    for (const box of companion ? [...vieBoxes, companion] : vieBoxes) {
      const rect = this.boxRect(box);
      if (!rect || !inside(rect, stage) || !inside(rect, view)) return false;
      rects.push(rect);
    }
    const own = rects.slice(0, vieBoxes.length);
    for (const el of document.querySelectorAll(OBSTACLES)) {
      if (this.host.anchor.contains(el)) continue;
      const r = el.getBoundingClientRect();
      if (r.width === 0 || r.height === 0) continue;
      if (own.some((rect) => intersects(rect, r))) return false;
    }
    return true;
  }

  /** A manifest box (Blender x and z, metres, around Vie's root) in client pixels. */
  private boxRect(box: EggBox): Rect | null {
    const a = this.vie.planeToClient(box.x[0], box.z[0]);
    const b = this.vie.planeToClient(box.x[1], box.z[1]);
    if (!a || !b) return null;
    return {
      left: Math.min(a.x, b.x),
      right: Math.max(a.x, b.x),
      top: Math.min(a.y, b.y),
      bottom: Math.max(a.y, b.y),
    };
  }

  // ---------------------------------------------------------------- interactions

  /** Whether an interaction may start now (never over a notification). */
  private mayInteract(): boolean {
    if (this.inputs.rules.reduced || !this.visible) return false;
    return mayInteractOver(this.layer);
  }

  private click(): void {
    const now = Date.now();
    this.clicks = [...this.clicks.filter((t) => now - t < CLICK_SERIES_MS), now];
    if (!this.mayInteract()) return;
    if (this.mood() === 'sleep') {
      this.clicks = [];
      this.awakeUntil = now + AWAKE_AFTER_CLICK_MS;
      this.cut();
      this.layer = 'interaction';
      this.play(CLIPS.wake, () => this.toBase());
      return;
    }
    const current = this.layer === 'interaction' ? this.vie.currentClip : null;
    // A tickle plays to its end; clicks meanwhile are not queued.
    if (current === CLIPS.tickle) {
      this.clicks = [];
      return;
    }
    if (this.clicks.length >= 3) {
      this.clicks = [];
      if (now - this.lastTickle >= TICKLE_COOLDOWN_MS && this.vie.hasClip(CLIPS.tickle)) {
        this.lastTickle = now;
        this.interact(CLIPS.tickle);
      }
      return;
    }
    // The second click of a series lets the wave go on (no restart); only the third tickles.
    if (current === CLIPS.wave) return;
    this.interact(CLIPS.wave);
  }

  private interact(clip: string): void {
    if (!this.vie.hasClip(clip)) return;
    this.cut();
    this.layer = 'interaction';
    this.play(clip, () => this.toBase(), 0.15);
  }

  private stroke(x: number, y: number): void {
    const a = this.host.anchor.getBoundingClientRect();
    // The head: the upper half of Vie's square.
    if (y > a.top + a.height * 0.5 || this.layer === 'interaction') {
      this.pet = null;
      return;
    }
    const now = Date.now();
    const pet = this.pet;
    if (!pet || now - pet.last > PET_WINDOW_MS) {
      this.pet = { last: now, travel: 0, x, dir: 0, turns: 0 };
      return;
    }
    const dx = x - pet.x;
    const dir = Math.sign(dx);
    if (dir !== 0 && pet.dir !== 0 && dir !== pet.dir) pet.turns += 1;
    if (dir !== 0) pet.dir = dir;
    pet.travel += Math.abs(dx);
    pet.x = x;
    pet.last = now;
    if (
      pet.turns >= 2 &&
      pet.travel >= PET_TRAVEL_PX &&
      this.mayInteract() &&
      this.mood() !== 'sleep'
    ) {
      this.pet = null;
      this.interact(CLIPS.pat);
    }
  }

  private startDrag(): void {
    if (!this.mayInteract() || this.mood() === 'sleep' || !this.press?.plane) {
      this.press = null;
      return;
    }
    this.cut();
    this.dragging = true;
    this.layer = 'interaction';
    this.host.anchor.dataset.dragging = 'true';
    if (this.vie.hasClip(CLIPS.drag)) this.vie.play(CLIPS.drag, { fade: 0.1 });
  }

  private drag(clientX: number, clientY: number): void {
    const from = this.press?.plane;
    const to = this.vie.clientToPlane(clientX, clientY);
    if (!from || !to) return;
    this.vie.model.position.set(rubberBand(to.x - from.x), rubberBand(to.y - from.y), 0);
    this.vie.requestFrame();
  }

  private endDrag(): void {
    this.dragging = false;
    delete this.host.anchor.dataset.dragging;
    const position = this.vie.model.position;
    const start = { x: position.x, y: position.y };
    let t = 0;
    const off = this.vie.addStepHook((delta) => {
      t = Math.min(SPRING_BACK_S, t + delta);
      const k = 1 - Math.pow(1 - t / SPRING_BACK_S, 3);
      position.set(start.x * (1 - k), start.y * (1 - k), 0);
      if (t < SPRING_BACK_S) return true;
      off();
      return false;
    });
    this.unhooks.push(off);
    this.vie.requestFrame();
    // A notification that arrived during the drag keeps Vie: only the spring-back runs.
    if (this.layer !== 'interaction') return;
    if (this.vie.hasClip(CLIPS.release)) this.play(CLIPS.release, () => this.toBase(), 0.1);
    else this.toBase();
  }

  /** The window went away mid-drag: Vie snaps home without a rebound. */
  private cancelDrag(): void {
    this.dragging = false;
    delete this.host.anchor.dataset.dragging;
    this.vie.model.position.set(0, 0, 0);
  }

  // ---------------------------------------------------------------- helpers

  /**
   * Plays a one-shot clip and runs `onEnd` once when it ends. If the end never arrives (lost
   * event, lost GPU context, an exception elsewhere), a one-shot watchdog runs it instead.
   */
  private play(clip: string, onEnd: () => void, fade = 0.2): void {
    if (!this.vie.hasClip(clip)) {
      onEnd();
      return;
    }
    const token = ++this.playToken;
    let ended = false;
    const end = () => {
      if (ended || token !== this.playToken) return;
      ended = true;
      onEnd();
    };
    this.vie.play(clip, { fade, onEnd: end });
    const seconds = this.vie.getClip(clip)?.duration ?? clipSeconds(clip);
    this.later(
      () => {
        if (ended || token !== this.playToken) return;
        console.warn(`Vie: clip ${clip} did not report its end; moving on`);
        end();
      },
      seconds * 1000 * WATCHDOG_FACTOR + WATCHDOG_EXTRA_MS,
    );
  }

  /** Stops whatever runs above the base: eggs, plans, drag offset. The voice keeps speaking. */
  private cut(): void {
    this.playToken += 1;
    this.demoToken += 1;
    this.planner.cancel();
    if (this.eggs.playing) this.eggs.stop('interrupted');
    window.clearTimeout(this.idleTimer);
    this.endGlance();
    this.clearHold();
    for (const off of this.unhooks) off();
    this.unhooks = [];
    if (!this.dragging) this.vie.model.position.set(0, 0, 0);
  }

  private clearHold(): void {
    window.clearTimeout(this.holdTimer);
    this.holdTimer = undefined;
  }

  private later(run: () => void, ms: number): void {
    const id = window.setTimeout(() => {
      this.timers.delete(id);
      if (!this.disposed) run();
    }, ms);
    this.timers.add(id);
  }

  private clearTimers(): void {
    for (const id of this.timers) window.clearTimeout(id);
    this.timers.clear();
    window.clearTimeout(this.idleTimer);
    window.clearTimeout(this.eggTimer);
    this.eggTimer = undefined;
    this.endGlance();
    this.clearHold();
  }
}

type EggSide = 'normal' | 'mirrored';

/** A box mirrored left-right around Vie's root. */
function flip(box: EggBox): EggBox {
  return { x: [-box.x[1], -box.x[0]], z: box.z };
}

/** E03's box for a flight to the left: mirrored around Vie's root. */
function mirror(box: EggBox, side: number): EggBox {
  return side < 0 ? flip(box) : box;
}
