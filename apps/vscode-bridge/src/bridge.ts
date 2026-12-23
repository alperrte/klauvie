// What a window does with a request. Two steps, because only one window may act: every asked
// window first says whether the conversation belongs to it. Klauvie then confirms exactly one,
// brings it to the front, and only that window opens the provider's own link.

import {
  type Ask,
  MAX_LIFETIME_MS,
  type Refusal,
  type Reply,
  type RequestFile,
  parseAsk,
  parseGo,
} from './protocol.ts';

export const FOCUS_WAIT_MS = 6_000;
const MAX_PENDING = 8;

export type ShowAsk = Extract<Ask, { action: 'show' }>;

/** Everything outside this module, so the rules can be tested without VS Code. */
export type Surroundings = {
  now(): number;
  reply(file: RequestFile, reply: Reply): void;
  /** Whether the conversation can be shown in this window. */
  check(ask: ShowAsk): Promise<{ held: boolean } | Refusal>;
  /** Resolves with true once the window has the focus, or with false after `limit`. */
  focused(limit: number): Promise<boolean>;
  open(ask: ShowAsk): Promise<boolean>;
  titles(sessions: string[]): Promise<{ session: string; title: string }[]>;
};

export class Bridge {
  readonly #outside: Surroundings;
  /** Requests this window answered with `ready`, waiting for the confirmation. */
  readonly #ready = new Map<string, ShowAsk>();
  /** Every request ID seen, until no message with it could be valid any more. */
  readonly #seen = new Map<string, number>();
  #opening = false;

  constructor(outside: Surroundings) {
    this.#outside = outside;
  }

  async receive(file: RequestFile, text: string | null): Promise<void> {
    if (text === null) return;
    const now = this.#outside.now();
    for (const [id, until] of this.#seen) if (until <= now) this.#seen.delete(id);
    for (const [id, ask] of this.#ready) if (ask.expires <= now) this.#ready.delete(id);
    if (file.kind === 'go') return this.#go(file, text);

    const ask = parseAsk(text, file, now);
    if (!ask || this.#seen.has(ask.request) || this.#seen.size >= 64) return;
    this.#seen.set(ask.request, now + 2 * MAX_LIFETIME_MS);
    if (ask.action === 'titles') {
      const titles = await this.#outside.titles(ask.sessions).catch(() => []);
      this.#outside.reply(file, { state: 'titles', titles });
      return;
    }
    const answer = await this.#outside.check(ask).catch((): Refusal => 'unverified');
    if (typeof answer === 'string') {
      this.#outside.reply(file, { state: 'refused', reason: answer });
    } else if (this.#outside.now() < ask.expires && this.#ready.size < MAX_PENDING) {
      this.#ready.set(ask.request, ask);
      this.#outside.reply(file, { state: 'ready', held: answer.held });
    }
  }

  async #go(file: RequestFile, text: string): Promise<void> {
    const ask = this.#ready.get(file.request);
    if (!ask || !parseGo(text, file)) return;
    // Used up, whatever comes of it.
    this.#ready.delete(file.request);
    if (this.#opening) return this.#refuse(file, 'notOpened');
    this.#opening = true;
    try {
      const left = Math.min(FOCUS_WAIT_MS, ask.expires - this.#outside.now());
      if (!(await this.#outside.focused(left))) return this.#refuse(file, 'notFocused');
      if (!(await this.#outside.open(ask))) return this.#refuse(file, 'notOpened');
      this.#outside.reply(file, { state: 'opened' });
    } catch {
      this.#refuse(file, 'notOpened');
    } finally {
      this.#opening = false;
    }
  }

  #refuse(file: RequestFile, reason: Refusal): void {
    this.#outside.reply(file, { state: 'refused', reason });
  }
}
