// The one owner of Vie's voice in the main window (KL-016B). It lives as long as the app's shell,
// not as long as a screen: Sessions, History, Settings, the side panels and a minimised window all
// hear the same queue. The popup window speaks for itself; the backend sends every notice to only
// one of the two (`PopupEvent::InApp`), and `voice.ts` keeps their lines from overlapping.
//
// One line at a time. A desk Vie on screen (the performer) starts the line on its gesture; without
// one the line starts at once, and a gesture that is cut or never comes does not cost the line.
import type { PopupView } from '../api/types';
import type { Locale } from '../i18n';
import { reserveSpeech, speakerFreeAt, type Speech } from './voice';
import { enqueue, isStale, type QueuedNotice } from './voiceQueue';

/** Starts the line now, or returns it when it already plays; null when there is nothing to hear. */
export type StartLine = () => Speech | null;

/** Shows a notice. `start` is null for a silent one. False: nothing on screen can show it. */
export type Performer = (notice: PopupView, start: StartLine | null) => boolean;

/** Notices that arrive together are ordered before the first one speaks. */
export const SETTLE_MS = 100;
/** The pause between two lines. */
export const GAP_MS = 400;
/** The performer has this long to reach the gesture its line belongs to. */
export const CUE_WAIT_MS = 3_000;

/** The line being said, or about to be. */
interface Turn {
  readonly queued: QueuedNotice;
  readonly start: StartLine;
  line: Speech | null;
  timer: number | undefined;
}

export class Announcer {
  private queue: QueuedNotice[] = [];
  private turn: Turn | null = null;
  private timer: number | undefined;
  private performer: Performer | null = null;
  private enabled = false;
  private locale: Locale = 'en';
  private isCurrent: (notice: PopupView) => boolean = () => true;

  /** The user's voice switch and language. Switching the voice off also empties the queue. */
  configure(settings: { enabled: boolean; locale: Locale }): void {
    const silenced = this.enabled && !settings.enabled;
    this.enabled = settings.enabled;
    this.locale = settings.locale;
    if (silenced) this.reset();
  }

  add(notice: PopupView): void {
    this.queue = enqueue(this.queue, notice, Date.now());
    this.next(SETTLE_MS);
  }

  /** Drops what waits and no longer passes `isCurrent`, now and for later arrivals. */
  retain(isCurrent: (notice: PopupView) => boolean): void {
    this.isCurrent = isCurrent;
    this.prune();
    const { turn } = this;
    if (turn && !turn.line && !isCurrent(turn.queued.notice)) this.end(turn);
  }

  /** The desk Vie takes the stage; the returned function takes it off again. */
  attach(performer: Performer): () => void {
    this.performer = performer;
    return () => {
      if (this.performer !== performer) return;
      this.performer = null;
      if (this.turn) this.begin(this.turn);
    };
  }

  /** Silence at once: the line stops and nothing waits. */
  reset(): void {
    this.queue = [];
    window.clearTimeout(this.timer);
    this.timer = undefined;
    const { turn } = this;
    this.turn = null;
    window.clearTimeout(turn?.timer);
    turn?.line?.stop();
  }

  private prune(): void {
    const now = Date.now();
    this.queue = this.queue.filter(
      (queued) => !isStale(queued, now) && this.isCurrent(queued.notice),
    );
  }

  private next(delay: number): void {
    if (this.turn || this.timer !== undefined) return;
    this.timer = window.setTimeout(() => {
      this.timer = undefined;
      this.pump();
    }, delay);
  }

  /** Says the first notice that has a line. Of those without one, only the first is shown. */
  private pump(): void {
    this.prune();
    if (this.queue.length === 0) return;
    const now = Date.now();
    const freeAt = speakerFreeAt(now);
    if (freeAt > now) {
      this.next(freeAt - now);
      return;
    }
    let silent: PopupView | null = null;
    for (let queued = this.queue.shift(); queued; queued = this.queue.shift()) {
      const { notice } = queued;
      const reserved = reserveSpeech({
        receipt: notice.id,
        kind: notice.kind,
        provider: notice.provider,
        locale: this.locale,
        enabled: this.enabled,
      });
      if (reserved) {
        this.say(queued, reserved.start);
        return;
      }
      silent ??= notice;
    }
    if (silent) this.performer?.(silent, null);
  }

  private say(queued: QueuedNotice, start: StartLine): void {
    const turn: Turn = { queued, start, line: null, timer: undefined };
    this.turn = turn;
    turn.timer = window.setTimeout(() => this.begin(turn), CUE_WAIT_MS);
    if (!this.performer?.(queued.notice, () => this.begin(turn))) this.begin(turn);
  }

  /** Starts the turn's line once, whoever asks first: the gesture, the timer or a lost stage. */
  private begin(turn: Turn): Speech | null {
    if (this.turn !== turn) return null;
    if (turn.line) return shared(turn.line);
    window.clearTimeout(turn.timer);
    const line = turn.start();
    if (line) {
      turn.line = line;
      void line.done.then(() => this.end(turn));
      return shared(line);
    }
    // The popup window took the speaker in between: wait for it, but not forever.
    const now = Date.now();
    const freeAt = speakerFreeAt(now);
    if (freeAt > now && !isStale(turn.queued, freeAt)) {
      turn.timer = window.setTimeout(() => this.begin(turn), freeAt - now);
    } else {
      this.end(turn);
    }
    return null;
  }

  private end(turn: Turn): void {
    if (this.turn !== turn) return;
    window.clearTimeout(turn.timer);
    this.turn = null;
    if (this.queue.length > 0) this.next(GAP_MS);
  }
}

/** The line as a performer sees it: leaving the stage does not cut the voice. */
function shared(line: Speech): Speech {
  return { ...line, stop: () => undefined };
}

export const announcer = new Announcer();
