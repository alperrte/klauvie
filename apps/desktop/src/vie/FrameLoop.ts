// On-demand frame scheduler for the Vie renderer. Nothing runs until `request()` is called, and
// the loop stops itself the first time the callback says no more frames are needed (0 FPS idle).
// While it runs, frames are capped (default 30 FPS), and between two frames it sleeps on a timer
// instead of waking on every refresh of the display (240 times a second on a 240 Hz one). The browser
// hooks are injectable so the scheduling rules can be tested without a browser.

export interface FrameLoopHooks {
  raf: (cb: (time: number) => void) => number;
  caf: (id: number) => void;
  wait: (cb: () => void, ms: number) => number;
  cancelWait: (id: number) => void;
}

const BROWSER_HOOKS: FrameLoopHooks = {
  raf: (cb) => window.requestAnimationFrame(cb),
  caf: (id) => window.cancelAnimationFrame(id),
  wait: (cb, ms) => window.setTimeout(cb, ms),
  cancelWait: (id) => window.clearTimeout(id),
};

/** Longest time step handed to the callback, so a stalled frame does not make an animation jump. */
const MAX_STEP_SECONDS = 0.1;

/** The timer ends this long before the next frame is due, so a late timer does not cost a frame. */
const WAKE_EARLY_MS = 12;

export class FrameLoop {
  private id = 0;
  /** `id` belongs to the timer between two frames, not to an animation frame. */
  private waiting = false;
  private paused = false;
  private disposed = false;
  /** Timestamp of the last callback; null when idle, so the first frame after idle has a zero step. */
  private last: number | null = null;
  private readonly interval: number;

  /**
   * @param step Runs one frame with the elapsed seconds; returns true when another frame is needed.
   */
  constructor(
    private readonly step: (deltaSeconds: number) => boolean,
    maxFps = 30,
    private readonly hooks: FrameLoopHooks = BROWSER_HOOKS,
  ) {
    // A frame that comes a little early (vsync jitter) still counts.
    this.interval = 1000 / maxFps - 2;
  }

  get scheduled(): boolean {
    return this.id !== 0;
  }

  /** Makes sure one frame will run. Does nothing when paused, disposed or already scheduled. */
  request(): void {
    if (this.paused || this.disposed || this.id !== 0) return;
    this.schedule();
  }

  /** Stops scheduling. The next `resume()` starts with a zero time step. */
  pause(): void {
    this.paused = true;
    this.cancel();
  }

  resume(): void {
    if (this.disposed) return;
    this.paused = false;
    this.request();
  }

  dispose(): void {
    this.disposed = true;
    this.cancel();
  }

  private cancel(): void {
    if (this.id !== 0) {
      if (this.waiting) this.hooks.cancelWait(this.id);
      else this.hooks.caf(this.id);
    }
    this.id = 0;
    this.waiting = false;
    this.last = null;
  }

  /** The next frame: at once from idle, after a sleep right after a drawn frame. */
  private schedule(): void {
    const sleep = this.interval - WAKE_EARLY_MS;
    if (this.last === null || sleep <= 0) {
      this.id = this.hooks.raf(this.tick);
      return;
    }
    this.waiting = true;
    this.id = this.hooks.wait(() => {
      this.waiting = false;
      this.id = this.hooks.raf(this.tick);
    }, sleep);
  }

  private readonly tick = (time: number): void => {
    this.id = 0;
    if (this.paused || this.disposed) return;
    if (this.last !== null && time - this.last < this.interval) {
      this.id = this.hooks.raf(this.tick);
      return;
    }
    const delta = this.last === null ? 0 : Math.min((time - this.last) / 1000, MAX_STEP_SECONDS);
    this.last = time;
    const more = this.step(delta);
    if (this.paused || this.disposed) return;
    // The step may have called request() itself; never schedule twice.
    if (this.id !== 0) return;
    if (more) {
      this.schedule();
    } else {
      this.last = null;
    }
  };
}
