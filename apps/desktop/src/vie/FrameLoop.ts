// On-demand frame scheduler for the Vie renderer. Nothing runs until `request()` is called, and
// the loop stops itself the first time the callback says no more frames are needed (0 FPS idle).
// While it runs, frames are capped (default 30 FPS). The browser hooks are injectable so the
// scheduling rules can be tested without a browser.

export interface FrameLoopHooks {
  raf: (cb: (time: number) => void) => number;
  caf: (id: number) => void;
}

const BROWSER_HOOKS: FrameLoopHooks = {
  raf: (cb) => window.requestAnimationFrame(cb),
  caf: (id) => window.cancelAnimationFrame(id),
};

/** Longest time step handed to the callback, so a stalled frame does not make an animation jump. */
const MAX_STEP_SECONDS = 0.1;

export class FrameLoop {
  private id = 0;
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
    this.id = this.hooks.raf(this.tick);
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
    if (this.id !== 0) this.hooks.caf(this.id);
    this.id = 0;
    this.last = null;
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
      this.id = this.hooks.raf(this.tick);
    } else {
      this.last = null;
    }
  };
}
