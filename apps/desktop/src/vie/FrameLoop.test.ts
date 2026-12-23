import { describe, expect, it, vi } from 'vitest';

import { FrameLoop, type FrameLoopHooks } from './FrameLoop';

/** Hand-driven browser hooks: timers and frames only run when the test calls `run(time)`. */
function fakeHooks() {
  let nextId = 1;
  let now = 0;
  let wakeUps = 0;
  const queue = new Map<number, (time: number) => void>();
  const timers = new Map<number, { due: number; cb: () => void }>();
  const hooks: FrameLoopHooks = {
    raf: (cb) => {
      const id = nextId++;
      queue.set(id, cb);
      return id;
    },
    caf: (id) => {
      queue.delete(id);
    },
    wait: (cb, ms) => {
      const id = nextId++;
      timers.set(id, { due: now + ms, cb });
      return id;
    },
    cancelWait: (id) => {
      timers.delete(id);
    },
  };
  return {
    hooks,
    pending: () => queue.size + timers.size,
    wakeUps: () => wakeUps,
    /** The display refreshes at `time`: timers due by then have run before it. */
    run(time: number) {
      now = time;
      for (const [id, timer] of [...timers]) {
        if (timer.due > time) continue;
        timers.delete(id);
        timer.cb();
      }
      const callbacks = [...queue.values()];
      queue.clear();
      wakeUps += callbacks.length;
      for (const cb of callbacks) cb(time);
    },
  };
}

describe('FrameLoop', () => {
  it('does nothing until a frame is requested (0 FPS idle)', () => {
    const raf = fakeHooks();
    const step = vi.fn(() => false);
    const loop = new FrameLoop(step, 30, raf.hooks);
    expect(raf.pending()).toBe(0);
    expect(loop.scheduled).toBe(false);
    expect(step).not.toHaveBeenCalled();
  });

  it('runs one frame for a request and goes idle when the step needs no more', () => {
    const raf = fakeHooks();
    const step = vi.fn(() => false);
    const loop = new FrameLoop(step, 30, raf.hooks);
    loop.request();
    expect(loop.scheduled).toBe(true);
    raf.run(1000);
    expect(step).toHaveBeenCalledTimes(1);
    expect(raf.pending()).toBe(0);
    expect(loop.scheduled).toBe(false);
  });

  it('never schedules twice for repeated requests', () => {
    const raf = fakeHooks();
    const loop = new FrameLoop(() => false, 30, raf.hooks);
    loop.request();
    loop.request();
    loop.request();
    expect(raf.pending()).toBe(1);
  });

  it('does not schedule twice when the step requests a frame itself', () => {
    const raf = fakeHooks();
    const self: { loop?: FrameLoop } = {};
    const loop = new FrameLoop(
      () => {
        self.loop?.request();
        return true;
      },
      30,
      raf.hooks,
    );
    self.loop = loop;
    loop.request();
    raf.run(1000);
    expect(raf.pending()).toBe(1);
  });

  it('caps frames at the target rate while animating', () => {
    const raf = fakeHooks();
    const step = vi.fn(() => true);
    const loop = new FrameLoop(step, 30, raf.hooks);
    loop.request();
    // A 60 Hz display delivers a callback every ~16.7 ms; only about every second one may run.
    for (let t = 1000; t < 2000; t += 1000 / 60) raf.run(t);
    expect(step.mock.calls.length).toBeGreaterThanOrEqual(29);
    expect(step.mock.calls.length).toBeLessThanOrEqual(31);
    expect(loop.scheduled).toBe(true);
  });

  it('keeps the frame rate on a 240 Hz display without waking on every refresh', () => {
    const raf = fakeHooks();
    const step = vi.fn(() => true);
    const loop = new FrameLoop(step, 30, raf.hooks);
    loop.request();
    for (let i = 0; i < 240; i += 1) raf.run(1000 + (i * 1000) / 240);
    expect(step.mock.calls.length).toBeGreaterThanOrEqual(29);
    expect(step.mock.calls.length).toBeLessThanOrEqual(31);
    expect(raf.wakeUps()).toBeLessThan(140);
  });

  it('leaves no timer behind when it is paused or disposed between two frames', () => {
    const raf = fakeHooks();
    const step = vi.fn(() => true);
    const loop = new FrameLoop(step, 30, raf.hooks);
    loop.request();
    raf.run(1000);
    expect(raf.pending()).toBe(1);
    loop.pause();
    expect(raf.pending()).toBe(0);
    loop.resume();
    raf.run(2000);
    loop.dispose();
    expect(raf.pending()).toBe(0);
    raf.run(3000);
    expect(step).toHaveBeenCalledTimes(2);
  });

  it('gives the first frame after idle a zero step and caps long stalls', () => {
    const raf = fakeHooks();
    const deltas: number[] = [];
    const loop = new FrameLoop(
      (delta) => {
        deltas.push(delta);
        return deltas.length < 2;
      },
      30,
      raf.hooks,
    );
    loop.request();
    raf.run(5000);
    raf.run(5000 + 2000); // a stalled frame: 2 s late
    expect(deltas).toEqual([0, 0.1]);
    // After going idle the next run starts from zero again.
    loop.request();
    raf.run(60_000);
    expect(deltas[2]).toBe(0);
  });

  it('stops while paused and resumes with a zero step', () => {
    const raf = fakeHooks();
    const deltas: number[] = [];
    const loop = new FrameLoop(
      (delta) => {
        deltas.push(delta);
        return true;
      },
      30,
      raf.hooks,
    );
    loop.request();
    raf.run(1000);
    loop.pause();
    expect(raf.pending()).toBe(0);
    loop.request(); // ignored while paused
    expect(raf.pending()).toBe(0);
    loop.resume();
    expect(raf.pending()).toBe(1);
    raf.run(9000);
    expect(deltas).toEqual([0, 0]);
  });

  it('is inert after dispose', () => {
    const raf = fakeHooks();
    const step = vi.fn(() => true);
    const loop = new FrameLoop(step, 30, raf.hooks);
    loop.request();
    loop.dispose();
    expect(raf.pending()).toBe(0);
    loop.request();
    loop.resume();
    expect(raf.pending()).toBe(0);
    expect(step).not.toHaveBeenCalled();
  });
});
