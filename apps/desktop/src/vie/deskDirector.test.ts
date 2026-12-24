import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
  CLIPS,
  CURSOR_COOLDOWN_MS,
  CURSOR_DWELL_MS,
  CURSOR_STILL_PX,
  CURSOR_HOLD_MS,
  CURSOR_OUT_MS,
  CURSOR_RETURN_MS,
  HOLD_LOOP_MS,
  IDLE_KIND_CLIP,
  PENDING_EGG_AFTER_MS,
  cursorTurn,
  type Mood,
  type MotionRules,
} from './director';
import { EGGS } from './eggs';
import { VIE_INTERACTION_DEMOS, VIE_MAIN_DEMOS } from './preview';
import type { VieActivity } from './settings';
import type { Speech } from './voice';
import type { VieRenderer } from './VieRenderer';

// The egg stage and the curious planner load GLBs and start a worker: replaced by small fakes
// that only record what the director asked for.
const eggPlays = vi.hoisted(
  () => [] as { name: string; mirror: boolean; resolve: (ok: boolean) => void }[],
);
vi.mock('./eggs', () => {
  const box = { x: [-0.45, 0.45], z: [0, 0.955] };
  return {
    EGGS: {
      E01_Heart: { box, assets: [] },
      E08_StarPlay: { box, assets: [] },
      E02_SleepAccident: { box, assets: [] },
      // Reaches far to the right: on a stage whose right side is short it fits only mirrored.
      E05_DogChase: { box: { x: [-0.45, 3], z: [0, 0.955] }, assets: [] },
    },
    EggStage: class {
      playing: string | null = null;
      play(name: string, opts: { mirror?: boolean } = {}) {
        this.playing = name;
        return new Promise<boolean>((resolve) =>
          eggPlays.push({ name, mirror: opts.mirror === true, resolve }),
        );
      }
      stop() {
        this.playing = null;
      }
      dispose() {}
    },
  };
});
vi.mock('./curious', () => ({
  CURIOUS_AIMED: 'E03_CuriousCursor@cursor',
  CuriousPlanner: class {
    plan() {
      return Promise.reject(new Error('no worker in tests'));
    }
    cancel() {}
    dispose() {}
  },
}));

import {
  BREATH_MS,
  DEMO_HOLD_MS,
  DEMO_POSE_MS,
  DeskDirector,
  PENDING_THINK_EVERY_MS,
  PENDING_THINK_MS,
  TICKLE_COOLDOWN_MS,
} from './deskDirector';

/** A renderer that never draws: it records clips and lets a test end them by hand. */
class FakeVie {
  currentClip: string | null = 'REST';
  currentTime = 0;
  isPlaying = false;
  plays: string[] = [];
  resumes: boolean[] = [];
  gaze: unknown = null;
  restFades: (number | undefined)[] = [];
  private ends = new Map<string, () => void>();
  readonly hooks = new Set<(delta: number) => boolean | void>();
  readonly model = {
    position: { x: 0, y: 0, set: vi.fn() },
    rotation: { y: 0 },
    scale: { y: 1 },
  };
  hasClip = (clip: string) => clip !== 'missing';
  getClip = () => ({ duration: 1 });
  play(clip: string, opts: { onEnd?: () => void } = {}) {
    this.plays.push(clip);
    this.currentClip = clip;
    this.currentTime = 0;
    this.isPlaying = true;
    this.ends.clear();
    if (opts.onEnd) this.ends.set(clip, opts.onEnd);
  }
  /** The clip reaches its end and reports it (as the mixer's "finished" event would). */
  finish(clip = this.currentClip ?? '') {
    this.isPlaying = false;
    this.currentTime = this.getClip().duration;
    const end = this.ends.get(clip);
    this.ends.delete(clip);
    end?.();
  }
  showPose(clip: string, opts: { fade?: number } = {}) {
    if (clip === 'REST') this.restFades.push(opts.fade);
    this.currentClip = clip;
    this.currentTime = 0;
    this.isPlaying = false;
  }
  resume(loop: boolean) {
    this.resumes.push(loop);
  }
  setGaze(at: unknown) {
    this.gaze = at;
  }
  setFraming() {}
  setMirrored() {}
  setActive() {}
  setMouthSource() {}
  requestFrame() {}
  addStepHook(hook: (delta: number) => boolean | void) {
    this.hooks.add(hook);
    return () => {
      this.hooks.delete(hook);
    };
  }
  /** Runs the step hooks for `ms` of frames at 30 FPS (the renderer would draw them). */
  step(ms: number) {
    for (let t = 0; t < ms; t += 1000 / 30) for (const hook of [...this.hooks]) hook(1 / 30);
  }
  clientToPlane(x: number, y: number) {
    return { x: (x - 500) / 100, y: (600 - y) / 100 };
  }
  /** One metre is 100 px, Vie's root at (500, 600): every box lies well inside the stage. */
  planeToClient(x: number, z: number) {
    return { x: 500 + x * 100, y: 600 - z * 100 };
  }
}

function rect(left: number, top: number, width: number, height: number) {
  return () => ({ left, top, width, height, right: left + width, bottom: top + height }) as DOMRect;
}

function host() {
  const stage = document.createElement('div');
  const anchor = document.createElement('div');
  stage.getBoundingClientRect = rect(0, 0, 1000, 700);
  anchor.getBoundingClientRect = rect(430, 460, 140, 140);
  return { stage, anchor };
}

const RULES: MotionRules = {
  reduced: false,
  idles: false,
  eggs: true,
  cursor: false,
  approach: false,
};

function director(
  opts: { mood?: Mood; activity?: VieActivity; rules?: Partial<MotionRules> } = {},
) {
  const vie = new FakeVie();
  const desk = new DeskDirector(
    vie as unknown as VieRenderer,
    host(),
    {
      mood: opts.mood ?? 'idle',
      activity: opts.activity ?? 'balanced',
      rules: { ...RULES, ...opts.rules },
    },
    () => 0,
  );
  return { vie, desk };
}

function press(desk: DeskDirector, id = 1) {
  const e = { button: 0, pointerId: id, clientX: 500, clientY: 520, pointerType: 'mouse' };
  desk.pointerDown(e as PointerEvent);
  desk.pointerUp(e as PointerEvent);
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(1_000_000);
  eggPlays.length = 0;
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  vi.spyOn(console, 'error').mockImplementation(() => {});
  Object.defineProperty(window, 'innerWidth', { value: 1000, configurable: true });
  Object.defineProperty(window, 'innerHeight', { value: 700, configurable: true });
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('DeskDirector recovery', () => {
  it('a clip whose end never arrives still hands Vie back after the watchdog', () => {
    const { vie, desk } = director();
    expect(desk.state.layer).toBe('wake');
    expect(vie.currentClip).toBe(CLIPS.wakeUp);
    // The "finished" event is lost: nothing calls vie.finish().
    vi.advanceTimersByTime(2_600);
    expect(desk.state.layer).toBeNull();
    expect(vie.currentClip).toBe(CLIPS.rest);
    press(desk);
    expect(desk.state).toMatchObject({ layer: 'interaction', clip: CLIPS.wave });
  });

  it('a stale end of an earlier clip does not cut the current one short', () => {
    const { vie, desk } = director();
    vie.finish();
    vi.advanceTimersByTime(1_000);
    press(desk);
    expect(vie.currentClip).toBe(CLIPS.wave);
    // The wake-up's old watchdog (at 2.5 s) does nothing to the wave...
    vi.advanceTimersByTime(1_600);
    expect(vie.currentClip).toBe(CLIPS.wave);
    // ...and the wave's own one (2.5 s after it began) hands Vie back.
    vi.advanceTimersByTime(1_000);
    expect(desk.state.layer).toBeNull();
    expect(vie.currentClip).toBe(CLIPS.rest);
  });

  it('a pending wait is a short thinking gesture that ends in REST, not a held pose', () => {
    const { vie, desk } = director({ mood: 'pending' });
    expect(desk.state).toMatchObject({ layer: 'pending', clip: CLIPS.thinkIn });
    vie.finish();
    expect(vie.currentClip).toBe(CLIPS.thinkHold);
    vi.advanceTimersByTime(PENDING_THINK_MS);
    expect(vie.currentClip).toBe(CLIPS.thinkOut);
    vie.finish();
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
    // Nothing brings the paw-on-cheek pose back on its own (idle gestures are off here).
    vi.advanceTimersByTime(10 * 60_000);
    expect(vie.currentClip).toBe(CLIPS.rest);
  });

  it('a pending wait is not a lock: a click is answered and Vie comes back to REST', () => {
    const { vie, desk } = director({ mood: 'pending' });
    vie.finish();
    expect(vie.currentClip).toBe(CLIPS.thinkHold);
    press(desk);
    expect(desk.state).toMatchObject({ layer: 'interaction', clip: CLIPS.wave });
    vie.finish();
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
    // The cut gesture's timer does not start its exit over the neutral pose.
    vi.advanceTimersByTime(PENDING_THINK_MS);
    expect(vie.currentClip).toBe(CLIPS.rest);
  });

  it('a wait that begins thinks once, then rests; one that ends leaves the thought', () => {
    const { vie, desk } = director();
    vie.finish();
    expect(vie.currentClip).toBe(CLIPS.rest);
    desk.setInputs({ mood: 'pending', activity: 'balanced', rules: RULES });
    expect(desk.state).toMatchObject({ layer: 'pending', clip: CLIPS.thinkIn });
    vie.finish();
    desk.setInputs({ mood: 'idle', activity: 'balanced', rules: RULES });
    expect(vie.currentClip).toBe(CLIPS.thinkOut);
    vie.finish();
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
  });

  it('while a session waits, idle slots think now and then (not every slot) and come back to REST', () => {
    const { vie, desk } = director({ mood: 'pending', rules: { idles: true } });
    vie.finish();
    vi.advanceTimersByTime(PENDING_THINK_MS);
    vie.finish();
    expect(vie.currentClip).toBe(CLIPS.rest);
    // The next slot (the first blink, due 3 s after the start) comes too soon after the thought:
    // an idle clip, back to REST.
    vi.advanceTimersByTime(3_000 - PENDING_THINK_MS);
    expect(desk.state).toMatchObject({ layer: 'idle', clip: IDLE_KIND_CLIP.blink });
    vie.finish();
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
    // Once PENDING_THINK_EVERY_MS has passed since the last thought, a slot thinks again.
    let thought = false;
    for (let i = 0; i < 400 && !thought; i += 1) {
      vi.advanceTimersByTime(500);
      if (desk.state.clip === CLIPS.thinkIn) thought = true;
      else if (vie.isPlaying) vie.finish();
    }
    expect(thought).toBe(true);
    expect(Date.now() - 1_000_000).toBeGreaterThanOrEqual(PENDING_THINK_EVERY_MS);
    vie.finish();
    vi.advanceTimersByTime(PENDING_THINK_MS);
    vie.finish();
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
  });

  it('with reduced motion a waiting Vie shows REST, not the thinking pose', () => {
    const { vie } = director({ mood: 'pending', rules: { reduced: true, eggs: false } });
    expect(vie.currentClip).toBe(CLIPS.rest);
  });

  it('a permission notice during a wait plays its exit and ends in REST', () => {
    const { vie, desk } = director({ mood: 'pending' });
    vie.finish();
    vi.advanceTimersByTime(PENDING_THINK_MS);
    vie.finish();
    desk.notice('permission', null);
    vie.finish(CLIPS.thinkIn);
    vi.advanceTimersByTime(1_800);
    expect(vie.currentClip).toBe(CLIPS.thinkOut);
    vie.finish();
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
  });

  it('a sleep hold finishes its cycle and rests instead of freezing mid-motion', () => {
    const { vie } = director({ mood: 'sleep' });
    vie.finish();
    expect(vie.currentClip).toBe(CLIPS.sleepHold);
    vi.advanceTimersByTime(HOLD_LOOP_MS);
    expect(vie.resumes.at(-1)).toBe(false);
  });

  it('a press whose release never came does not block the next one', () => {
    const { vie, desk } = director();
    vie.finish();
    desk.pointerDown({ button: 0, pointerId: 7, clientX: 500, clientY: 520 } as PointerEvent);
    press(desk, 8);
    expect(vie.currentClip).toBe(CLIPS.wave);
  });

  it('a voice line that never ends is given up and Vie leaves the notification', () => {
    const { vie, desk } = director();
    vie.finish();
    const stop = vi.fn();
    const line: Speech = {
      durationMs: 1_000,
      level: () => 0,
      stop,
      done: new Promise<void>(() => {}),
    };
    desk.notice('question', () => line);
    expect(desk.state.layer).toBe('notification');
    vie.finish(CLIPS.pullIn);
    expect(desk.state.layer).toBe('notification');
    vi.advanceTimersByTime(1_000 + 3_000);
    expect(stop).toHaveBeenCalled();
    vi.advanceTimersByTime(1_800);
    expect(vie.currentClip).toBe(CLIPS.pullOut);
    vie.finish();
    expect(desk.state.layer).toBeNull();
  });

  it('a used-up plan limit plays A05 and returns to REST', () => {
    const { vie, desk } = director();
    vie.finish();
    desk.limitNotice('limitReached');
    expect(vie.currentClip).toBe(CLIPS.depleted);
    vie.finish();
    vi.advanceTimersByTime(1_800);
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
  });

  it('a plan limit never cuts a notification from a session', () => {
    const { vie, desk } = director();
    vie.finish();
    desk.notice('question', null);
    desk.limitNotice('limitReached');
    expect(vie.currentClip).toBe(CLIPS.pullIn);
  });

  it('clicks over a notification are ignored', () => {
    const { vie, desk } = director();
    vie.finish();
    desk.notice('readyToReview', null);
    press(desk);
    expect(vie.currentClip).toBe(CLIPS.review);
  });
});

describe('DeskDirector clicks', () => {
  it('a second click lets the wave go on; the third tickles; the tickle has a cooldown', () => {
    const { vie, desk } = director();
    vie.finish();
    press(desk);
    press(desk);
    expect(vie.plays.filter((c) => c === CLIPS.wave)).toHaveLength(1);
    press(desk);
    expect(vie.currentClip).toBe(CLIPS.tickle);
    // Clicks during the tickle are not queued.
    press(desk);
    press(desk);
    press(desk);
    expect(vie.plays.filter((c) => c === CLIPS.tickle)).toHaveLength(1);
    vie.finish();
    vi.advanceTimersByTime(700);
    press(desk);
    press(desk);
    press(desk);
    expect(vie.plays.filter((c) => c === CLIPS.tickle)).toHaveLength(1);
    vie.finish();
    vi.advanceTimersByTime(TICKLE_COOLDOWN_MS);
    press(desk);
    press(desk);
    press(desk);
    expect(vie.plays.filter((c) => c === CLIPS.tickle)).toHaveLength(2);
  });

  it('a click wakes a sleeping Vie', () => {
    const { vie, desk } = director({ mood: 'sleep' });
    vie.finish();
    press(desk);
    expect(desk.state).toMatchObject({ layer: 'interaction', clip: CLIPS.wake });
  });
});

describe('DeskDirector idle gestures', () => {
  /** Runs the clock in small steps, ending every clip at once; returns [ms, clip] per play. */
  function run(vie: FakeVie, ms: number) {
    const start = Date.now();
    const seen: [number, string][] = [];
    let count = vie.plays.length;
    for (let t = 0; t < ms; t += 50) {
      vi.advanceTimersByTime(50);
      vie.step(50);
      while (count < vie.plays.length) seen.push([Date.now() - start, vie.plays[count++]!]);
      if (vie.isPlaying) vie.finish();
    }
    return seen;
  }

  it('each gesture keeps its own clock: blinks often, a double blink, a bob and a tilt', () => {
    const { vie } = director({ rules: { idles: true } });
    vie.finish();
    const seen = run(vie, 31_000);
    const blinks = seen.filter(([, clip]) => clip === IDLE_KIND_CLIP.blink).map(([at]) => at);
    // A blink about every 3 s (the fake random is 0: each clock's shortest gap)…
    expect(blinks.length).toBeGreaterThanOrEqual(7);
    // …and one double blink: two blinks back to back.
    expect(blinks.some((at, i) => i > 0 && at - blinks[i - 1]! <= 100)).toBe(true);
    expect(seen.some(([, clip]) => clip === IDLE_KIND_CLIP.bob)).toBe(true);
    expect(seen.some(([, clip]) => clip === IDLE_KIND_CLIP.tilt)).toBe(true);
    expect(seen.some(([, clip]) => clip === 'A07_Idle_Look')).toBe(false);
  });

  it('a finished blink needs no fade back to REST; a gesture cut short still has one', () => {
    const { vie, desk } = director({ rules: { idles: true } });
    vie.finish();
    vie.restFades = [];
    vi.advanceTimersByTime(3_000);
    expect(vie.currentClip).toBe(IDLE_KIND_CLIP.blink);
    vie.finish();
    expect(vie.currentClip).toBe(CLIPS.rest);
    expect(vie.restFades).toEqual([0]);

    vi.advanceTimersByTime(3_000);
    expect(vie.currentClip).toBe(IDLE_KIND_CLIP.blink);
    desk.setVisible(false);
    vie.restFades = [];
    desk.setVisible(true);
    expect(vie.restFades).toEqual([0.25]);
  });

  it('quiet only blinks and breathes, also while a session waits', () => {
    for (const mood of ['idle', 'pending'] as const) {
      const { vie, desk } = director({ mood, activity: 'quiet', rules: { idles: true } });
      // The wait's own opening thought (allowed in quiet) ends first.
      run(vie, 5_000);
      let breaths = 0;
      const clips = new Set<string>();
      for (let i = 0; i < 130; i += 1) {
        for (const [, clip] of run(vie, 1_000)) clips.add(clip);
        if (desk.state.layer === 'idle' && desk.state.clip === CLIPS.rest) breaths += 1;
      }
      clips.delete(CLIPS.rest);
      expect([...clips]).toEqual([IDLE_KIND_CLIP.blink]);
      expect(breaths).toBeGreaterThan(5);
    }
  });

  it('a breath lifts the body a little and settles back', () => {
    const { vie, desk } = director({ rules: { idles: true } });
    vie.finish();
    run(vie, 7_950);
    // At 8 s the breath is due (the blink at 9 s comes after it).
    vi.advanceTimersByTime(50);
    expect(desk.state).toMatchObject({ layer: 'idle', clip: CLIPS.rest });
    vie.step(BREATH_MS / 2);
    expect(vie.model.scale.y).toBeGreaterThan(1);
    vie.step(BREATH_MS);
    vi.advanceTimersByTime(BREATH_MS + 100);
    expect(vie.model.scale.y).toBe(1);
    expect(desk.state.layer).toBeNull();
  });

  it('a sleeping Vie makes no idle gesture', () => {
    const { vie } = director({ mood: 'sleep', rules: { idles: true } });
    vie.finish();
    const seen = run(vie, 30_000);
    expect(seen.map(([, clip]) => clip)).not.toContain(IDLE_KIND_CLIP.blink);
  });
});

describe('DeskDirector following the cursor', () => {
  // Vie's anchor is 430..570 × 460..600: its centre is (500, 530), its eyes (500, 516).
  const NEAR = { x: 560, y: 530 };
  const FAR = { x: 950, y: 60 };

  it('the eyes follow the pointer anywhere in the window; the body turns only when near', () => {
    const { vie, desk } = director({ rules: { cursor: true } });
    vie.finish();
    desk.trackPointer(FAR);
    expect(vie.gaze).toMatchObject({ x: 1, y: 1 });
    vie.step(500);
    expect(vie.model.rotation.y).toBe(0);
    desk.trackPointer(NEAR);
    const turn = cursorTurn(NEAR, { x: 500, y: 530 });
    vie.step(400);
    expect(vie.model.rotation.y).toBeGreaterThan(turn * 0.9);
    desk.trackPointer(null);
    expect(vie.gaze).toBeNull();
    vie.step(600);
    expect(Math.abs(vie.model.rotation.y)).toBeLessThan(0.01);
  });

  it('a pointer that rests near flies Vie toward it and back, then only a new movement counts', () => {
    const { vie, desk } = director({ rules: { cursor: true, approach: true, eggs: false } });
    vie.finish();
    desk.trackPointer(NEAR);
    vi.advanceTimersByTime(CURSOR_DWELL_MS - 10);
    expect(desk.state.layer).toBeNull();
    vi.advanceTimersByTime(10);
    expect(desk.state.layer).toBe('cursor');
    vie.step(CURSOR_OUT_MS + 50);
    // Toward the pointer (60 px to the right = 0.6 m), never more than the flight's reach.
    const [x, y] = vie.model.position.set.mock.calls.at(-1)!;
    expect(x).toBeCloseTo(0.6, 1);
    expect(y).toBeCloseTo(0, 5);
    vi.advanceTimersByTime(CURSOR_OUT_MS + CURSOR_HOLD_MS + CURSOR_RETURN_MS + 100);
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
    // Still there, only trembling: never a second flight.
    desk.trackPointer({ x: NEAR.x + CURSOR_STILL_PX - 1, y: NEAR.y });
    vi.advanceTimersByTime(CURSOR_COOLDOWN_MS * 5);
    expect(desk.state.layer).toBeNull();
    // A new movement and a new rest: one more.
    desk.trackPointer({ x: NEAR.x - 20, y: NEAR.y });
    vi.advanceTimersByTime(CURSOR_DWELL_MS);
    expect(desk.state.layer).toBe('cursor');
  });

  it('flies only as far as there is room, and a rest without room costs no cooldown', () => {
    const control = document.createElement('button');
    document.body.append(control);
    try {
      const { vie, desk } = director({ rules: { cursor: true, approach: true, eggs: false } });
      vie.finish();
      // 5 px beside Vie: not even the shortest flight fits.
      control.getBoundingClientRect = rect(575, 460, 60, 140);
      desk.trackPointer(NEAR);
      vi.advanceTimersByTime(CURSOR_DWELL_MS);
      expect(desk.state.layer).toBeNull();
      // 40 px beside Vie: half of the 60 px to the pointer fits.
      control.getBoundingClientRect = rect(610, 460, 60, 140);
      desk.trackPointer({ x: NEAR.x, y: NEAR.y + CURSOR_STILL_PX });
      desk.trackPointer(NEAR);
      vi.advanceTimersByTime(CURSOR_DWELL_MS);
      expect(desk.state.layer).toBe('cursor');
      vie.step(CURSOR_OUT_MS + 10);
      expect(vie.model.position.set.mock.calls.at(-1)![0]).toBeCloseTo(0.3, 5);
    } finally {
      control.remove();
    }
  });

  it('a movement right after a flight waits for the cooldown', () => {
    const { vie, desk } = director({ rules: { cursor: true, approach: true } });
    vie.finish();
    desk.trackPointer(NEAR);
    vi.advanceTimersByTime(CURSOR_DWELL_MS);
    expect(desk.state.layer).toBe('cursor');
    vi.advanceTimersByTime(CURSOR_OUT_MS + CURSOR_HOLD_MS + CURSOR_RETURN_MS + 100);
    desk.trackPointer({ x: NEAR.x - 20, y: NEAR.y });
    vi.advanceTimersByTime(CURSOR_COOLDOWN_MS - 2_000);
    expect(desk.state.layer).toBeNull();
    vi.advanceTimersByTime(1_000);
    expect(desk.state.layer).toBe('cursor');
  });

  it('a pointer that keeps moving near Vie gets no flight until it rests', () => {
    const { vie, desk } = director({ rules: { cursor: true, approach: true } });
    vie.finish();
    for (let i = 0; i < 12; i += 1) {
      desk.trackPointer({ x: NEAR.x - (i % 2) * 30, y: NEAR.y });
      vi.advanceTimersByTime(1_000);
      expect(desk.state.layer).toBeNull();
    }
    vi.advanceTimersByTime(CURSOR_DWELL_MS - 1_000);
    expect(desk.state.layer).toBe('cursor');
  });

  it('without the approach the eyes and the body follow, but Vie stays where it is', () => {
    const { vie, desk } = director({ activity: 'quiet', rules: { cursor: true } });
    vie.finish();
    desk.trackPointer(NEAR);
    vi.advanceTimersByTime(CURSOR_COOLDOWN_MS);
    expect(desk.state.layer).toBeNull();
    expect(vie.gaze).not.toBeNull();
  });

  it('a click beats the flight; a notification beats both and takes the eyes back', () => {
    const { vie, desk } = director({ rules: { cursor: true, approach: true } });
    vie.finish();
    desk.trackPointer(NEAR);
    vi.advanceTimersByTime(CURSOR_DWELL_MS);
    expect(desk.state.layer).toBe('cursor');
    press(desk);
    expect(desk.state).toMatchObject({ layer: 'interaction', clip: CLIPS.wave });
    desk.notice('question', null);
    expect(desk.state.layer).toBe('notification');
    expect(vie.gaze).toBeNull();
    desk.trackPointer(FAR);
    expect(vie.gaze).toBeNull();
  });

  it('a pointer moving near Vie holds automatic eggs back; one left lying there does not', async () => {
    const { vie, desk } = director({
      activity: 'playful',
      rules: { cursor: true, approach: true },
    });
    vie.finish();
    for (let i = 0; i < 31; i += 1) {
      desk.trackPointer({ x: NEAR.x - (i % 2) * 30, y: NEAR.y });
      await vi.advanceTimersByTimeAsync(1_000);
    }
    expect(eggPlays).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(eggPlays).toHaveLength(1);
  });

  it('a sleeping Vie does not follow the pointer and only a click wakes it', () => {
    const { vie, desk } = director({ mood: 'sleep', rules: { cursor: true, approach: true } });
    vie.finish();
    desk.trackPointer(NEAR);
    vi.advanceTimersByTime(CURSOR_DWELL_MS * 3);
    expect(vie.gaze).toBeNull();
    expect(desk.state.layer).toBeNull();
    const e = { button: 0, pointerId: 1, clientX: 500, clientY: 480, pointerType: 'mouse' };
    desk.pointerMove(e as PointerEvent);
    expect(vie.currentClip).toBe(CLIPS.sleepHold);
    press(desk);
    expect(vie.currentClip).toBe(CLIPS.wake);
  });

  it('with cursor tracking off nothing follows the pointer', () => {
    const { vie, desk } = director({ rules: { cursor: false } });
    vie.finish();
    desk.trackPointer(NEAR);
    vi.advanceTimersByTime(CURSOR_DWELL_MS * 2);
    expect(vie.gaze).toBeNull();
    expect(desk.state.layer).toBeNull();
  });
});

describe('DeskDirector Easter eggs', () => {
  it('quiet mode schedules no automatic egg', async () => {
    const { vie } = director({ activity: 'quiet' });
    vie.finish();
    await vi.advanceTimersByTimeAsync(60 * 60_000);
    expect(eggPlays).toHaveLength(0);
  });

  it('playful mode plays an egg on its own timer and plans the next one', async () => {
    const { vie, desk } = director({ activity: 'playful' });
    vie.finish();
    await vi.advanceTimersByTimeAsync(30_000);
    expect(eggPlays.map((p) => p.name)).toEqual(['E01_Heart']);
    expect(desk.state.layer).toBe('egg');
    eggPlays[0]?.resolve(true);
    // No end arrives (the fake stage never reports one): the egg's watchdog hands Vie back.
    await vi.advanceTimersByTimeAsync(3_000);
    expect(desk.state.layer).toBeNull();
    await vi.advanceTimersByTimeAsync(30_000);
    expect(eggPlays).toHaveLength(2);
    // The egg that played last is not picked again right away.
    expect(eggPlays[1]?.name).not.toBe('E01_Heart');
  });

  it('an egg whose end never arrives is cut by its watchdog', async () => {
    const { vie, desk } = director({ activity: 'playful' });
    vie.finish();
    await vi.advanceTimersByTimeAsync(30_000);
    eggPlays[0]?.resolve(true);
    await vi.advanceTimersByTimeAsync(3_000);
    expect(desk.state.layer).toBeNull();
    expect(vie.currentClip).toBe(CLIPS.rest);
  });

  it('a busy moment retries in 30–60 s instead of giving up', async () => {
    const { vie, desk } = director({ activity: 'playful' });
    vie.finish();
    await vi.advanceTimersByTimeAsync(30_000 - 100);
    desk.notice('readyToReview', null);
    await vi.advanceTimersByTimeAsync(100);
    expect(eggPlays).toHaveLength(0);
    vie.finish();
    await vi.advanceTimersByTimeAsync(1_800 + 30_000);
    expect(eggPlays).toHaveLength(1);
  });

  it('an old pending wait no longer holds eggs back; a fresh one does', async () => {
    const { vie } = director({ mood: 'pending', activity: 'playful' });
    vie.finish();
    await vi.advanceTimersByTimeAsync(2 * 60_000);
    expect(eggPlays).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(PENDING_EGG_AFTER_MS);
    expect(eggPlays).toHaveLength(1);
  });

  it('a sleeping Vie plays only the sleep egg', async () => {
    const { vie } = director({ mood: 'sleep', activity: 'playful' });
    vie.finish();
    await vi.advanceTimersByTimeAsync(2 * 60_000);
    expect(eggPlays.map((p) => p.name)).toEqual(['E02_SleepAccident']);
  });

  it('a hidden window plans no egg; showing it again does', async () => {
    const { vie, desk } = director({ activity: 'playful' });
    vie.finish();
    desk.setVisible(false);
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(eggPlays).toHaveLength(0);
    desk.setVisible(true);
    await vi.advanceTimersByTimeAsync(2 * 60_000);
    expect(eggPlays).toHaveLength(1);
  });

  it('dispose stops every timer', async () => {
    const { vie, desk } = director({ activity: 'playful' });
    vie.finish();
    desk.dispose();
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(eggPlays).toHaveLength(0);
  });
});

describe('DeskDirector previews ("Try the animations")', () => {
  // Every preview that is not an egg ends in the neutral REST pose, never on its last frame, and
  // Vie takes the next click; also while a session waits (KL-014G.1 live finding).
  for (const mood of ['idle', 'pending'] as const) {
    for (const demo of [...VIE_MAIN_DEMOS, ...VIE_INTERACTION_DEMOS]) {
      it(`${demo} ends in REST (${mood})`, () => {
        const { vie, desk } = director({ mood });
        // Let the opening gesture finish first.
        vie.finish();
        vi.advanceTimersByTime(PENDING_THINK_MS);
        vie.finish();
        expect(vie.currentClip).toBe(CLIPS.rest);
        expect(desk.demo(demo)).toBe('started');
        // Finish each step as it comes (held steps end on their own timer).
        for (let i = 0; i < 6 && desk.state.layer !== null; i += 1) {
          vie.finish();
          vi.advanceTimersByTime(DEMO_HOLD_MS);
        }
        expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
        vi.advanceTimersByTime(5 * 60_000);
        expect(vie.currentClip).toBe(CLIPS.rest);
        press(desk);
        expect(desk.state.layer).toBe('interaction');
      });
    }
  }

  it('plays a main animation through its steps and hands Vie back', () => {
    const { vie, desk } = director();
    vie.finish();
    expect(desk.demo('A02_NotificationPull')).toBe('started');
    expect(desk.state.layer).toBe('interaction');
    expect(vie.currentClip).toBe(CLIPS.pullIn);
    vie.finish();
    expect(vie.currentClip).toBe(CLIPS.pullHold);
    vi.advanceTimersByTime(DEMO_HOLD_MS);
    expect(vie.currentClip).toBe(CLIPS.pullOut);
    vie.finish();
    expect(desk.state.layer).toBeNull();
    expect(vie.currentClip).toBe(CLIPS.rest);
    // A new interaction is accepted right after.
    press(desk);
    expect(desk.state).toMatchObject({ layer: 'interaction', clip: CLIPS.wave });
  });

  it('plays the never-automatic celebration only because the user asked', () => {
    const { vie, desk } = director();
    vie.finish();
    expect(desk.demo('A03_Celebration')).toBe('started');
    expect(vie.currentClip).toBe('A03_Celebration');
  });

  it('never starts over a notification', () => {
    const { vie, desk } = director();
    vie.finish();
    desk.notice('readyToReview', null);
    expect(desk.demo('A01_WakeUp')).toBe('busy');
  });

  it('is cut at once by a real notification', () => {
    const { vie, desk } = director();
    vie.finish();
    expect(desk.demo('A06_Sleep')).toBe('started');
    expect(vie.currentClip).toBe(CLIPS.sleepIn);
    desk.notice('question', null);
    expect(desk.state.layer).toBe('notification');
    expect(vie.currentClip).toBe(CLIPS.pullIn);
    // The demo's remaining steps never come back.
    vi.advanceTimersByTime(DEMO_HOLD_MS * 2);
    expect(vie.plays).not.toContain(CLIPS.sleepHold);
  });

  it('with reduced motion shows a still pose, speaks once and returns', () => {
    const { vie, desk } = director({ rules: { reduced: true, eggs: false } });
    const stop = vi.fn();
    const line = { level: () => 0, stop, done: new Promise<void>(() => {}) } as unknown as Speech;
    const speak = vi.fn(() => line);
    expect(desk.demo('A04_Thinking', speak)).toBe('started');
    expect(vie.currentClip).toBe(CLIPS.thinkHold);
    expect(vie.isPlaying).toBe(false);
    expect(speak).toHaveBeenCalledTimes(1);
    expect(speak).toHaveBeenCalledWith('permission');
    vi.advanceTimersByTime(DEMO_POSE_MS);
    expect(desk.state.layer).toBeNull();
  });

  it('plays an egg on the side where it fits, mirrored when only that side has room', async () => {
    const { vie, desk } = director();
    vie.finish();
    expect(desk.demo('E01_Heart')).toBe('started');
    expect(eggPlays.at(-1)).toMatchObject({ name: 'E01_Heart', mirror: false });
    eggPlays.at(-1)?.resolve(true);
    await vi.advanceTimersByTimeAsync(3_000);
    expect(desk.state.layer).toBeNull();
    // Vie's root moves to x = 800: 3 m to the right would leave the 1000 px stage.
    vie.planeToClient = (x: number, z: number) => ({ x: 800 + x * 100, y: 600 - z * 100 });
    expect(desk.demo('E05_DogChase')).toBe('started');
    expect(eggPlays.at(-1)).toMatchObject({ name: 'E05_DogChase', mirror: true });
  });

  it('says when an egg has no room on either side', () => {
    const { vie, desk } = director();
    vie.finish();
    vie.planeToClient = (x: number, z: number) => ({ x: 500 + x * 400, y: 600 - z * 100 });
    expect(desk.demo('E05_DogChase')).toBe('noRoom');
    expect(desk.state.layer).toBeNull();
  });

  describe('a preview on a narrow desk (settings drawer open)', () => {
    // Added only for these tests so the random-egg picks elsewhere stay as they were.
    const extra = {
      E06_BirdChase: {
        box: { x: [-0.45, 0.85], z: [0, 1.1] },
        companion: { x: [-1.5, 2.1], z: [0.85, 2.1] },
        assets: [],
      },
      E11_ShortFlight: { box: { x: [-0.91, 1.01], z: [0, 1.15] }, assets: [] },
    } as unknown as typeof EGGS;
    beforeEach(() => Object.assign(EGGS, extra));
    afterEach(() => {
      for (const name of Object.keys(extra)) delete (EGGS as Record<string, unknown>)[name];
    });

    it('plays a chase whose companion runs past the stage edge; an automatic egg would not', () => {
      const { vie, desk } = director();
      vie.finish();
      // Root at x = 900: the bird's 3.6 m run leaves the 1000 px stage on both sides.
      vie.planeToClient = (x: number, z: number) => ({ x: 900 + x * 100, y: 600 - z * 100 });
      expect(desk.demo('E06_BirdChase')).toBe('started');
      expect(eggPlays.at(-1)).toMatchObject({ name: 'E06_BirdChase', mirror: false });
    });

    it('plays a flight on the side where most of Vie stays visible', () => {
      const { vie, desk } = director();
      vie.finish();
      // Root at x = 60: the flight's 0.91 m to the left crosses the stage's left edge by 31 px.
      vie.planeToClient = (x: number, z: number) => ({ x: 60 + x * 100, y: 600 - z * 100 });
      expect(desk.demo('E11_ShortFlight')).toBe('started');
      expect(eggPlays.at(-1)).toMatchObject({ name: 'E11_ShortFlight', mirror: false });
    });

    it('still says there is no room when the companion would leave the stage vertically', () => {
      const { vie, desk } = director();
      vie.finish();
      // The bird's 2.1 m rise reaches above the stage's top edge (y < 0).
      vie.planeToClient = (x: number, z: number) => ({ x: 500 + x * 100, y: 150 - z * 100 });
      expect(desk.demo('E06_BirdChase')).toBe('noRoom');
      expect(desk.state.layer).toBeNull();
    });

    it('still says there is no room when too little of Vie would show', () => {
      const { vie, desk } = director();
      vie.finish();
      // Root at x = 0: half of Vie's sweep lies left of the stage, on either side.
      vie.planeToClient = (x: number, z: number) => ({ x: x * 100, y: 600 - z * 100 });
      expect(desk.demo('E11_ShortFlight')).toBe('noRoom');
    });
  });

  it('is unavailable while hidden or after dispose', () => {
    const { vie, desk } = director();
    vie.finish();
    desk.setVisible(false);
    expect(desk.demo('A01_WakeUp')).toBe('unavailable');
    desk.setVisible(true);
    desk.dispose();
    expect(desk.demo('A01_WakeUp')).toBe('unavailable');
  });
});

describe('DeskDirector reactions (a screen answering the user)', () => {
  const GREETING = [CLIPS.wakeUp, CLIPS.wave];

  it('plays the clips one after the other and hands Vie back', () => {
    const { vie, desk } = director();
    vie.plays = [];
    expect(desk.react(GREETING)).toBe('started');
    expect(vie.plays).toEqual([CLIPS.wakeUp]);
    vie.finish();
    expect(vie.currentClip).toBe(CLIPS.wave);
    vie.finish();
    expect(desk.state).toMatchObject({ layer: null, clip: CLIPS.rest });
  });

  it('gives way to the next reaction and never returns to the old one', () => {
    const { vie, desk } = director();
    desk.react(GREETING);
    expect(desk.react([CLIPS.tickle])).toBe('started');
    expect(vie.currentClip).toBe(CLIPS.tickle);
    vie.finish();
    vi.advanceTimersByTime(20_000);
    expect(vie.plays).not.toContain(CLIPS.wave);
  });

  it('never covers a notification', () => {
    const { vie, desk } = director();
    desk.notice('question', null);
    const during = vie.currentClip;
    expect(desk.react(GREETING)).toBe('busy');
    expect(vie.currentClip).toBe(during);
  });

  it('skips a clip the model does not have', () => {
    const { vie, desk } = director();
    expect(desk.react(['missing', CLIPS.wave])).toBe('started');
    expect(vie.currentClip).toBe(CLIPS.wave);
    expect(desk.react(['missing'])).toBe('unavailable');
  });

  it('with reduced motion holds the last pose for a moment and plays nothing', () => {
    const { vie, desk } = director({ rules: { reduced: true, eggs: false } });
    vie.plays = [];
    expect(desk.react(GREETING)).toBe('started');
    expect(vie.currentClip).toBe(CLIPS.wave);
    vi.advanceTimersByTime(DEMO_POSE_MS);
    expect(vie.currentClip).toBe(CLIPS.rest);
    expect(vie.plays).toEqual([]);
  });
});

describe('a line of the first setup', () => {
  it('starts on the cue, and the mouth keeps following it through the next reaction', async () => {
    const { vie, desk } = director();
    vi.spyOn(vie, 'setMouthSource');
    vie.finish();
    let finish: () => void = () => undefined;
    const line: Speech = {
      durationMs: 5_000,
      level: () => 0.5,
      stop: vi.fn(),
      done: new Promise<void>((done) => (finish = done)),
    };
    const start = vi.fn(() => line);
    desk.react([CLIPS.wakeUp, CLIPS.wave], start);
    expect(start).not.toHaveBeenCalled();
    vie.finish();
    vie.finish();
    desk.speak(line);
    desk.react([CLIPS.tickle]);
    expect(vie.setMouthSource).toHaveBeenCalled();
    expect(vie.setMouthSource).not.toHaveBeenLastCalledWith(null);
    finish();
    await line.done;
    expect(vie.setMouthSource).toHaveBeenLastCalledWith(null);
  });
});
