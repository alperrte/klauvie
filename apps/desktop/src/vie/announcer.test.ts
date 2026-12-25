import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { PopupView } from '../api/types';
import type { Speech, SpeechRequest } from './voice';

const speaker = vi.hoisted(() => ({ freeAt: 0 }));
const reserveSpeech = vi.hoisted(() => vi.fn());
vi.mock('./voice', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./voice')>()),
  reserveSpeech,
  speakerFreeAt: (now: number) => Math.max(now, speaker.freeAt),
}));

import { Announcer, CUE_WAIT_MS, GAP_MS, SETTLE_MS, type StartLine } from './announcer';
import { WAIT_LIMIT_MS } from './voiceQueue';

const LINE_MS = 4_000;

/** Lines that played, with when they began; `overlaps` counts two at once. */
let spoken: { id: string; at: number; stopped: boolean }[];
let playing: number;
let overlaps: number;
let voiced: Set<string>;
let announcer: Announcer;

const notice = (id: string, kind: PopupView['kind'] = 'question'): PopupView => ({
  id,
  priority: kind === 'readyToReview' ? 'p2' : 'p1',
  kind,
  provider: 'claude',
  project: null,
  limit: null,
  more: 0,
});

function line(id: string, durationMs = LINE_MS): Speech {
  const entry = { id, at: Date.now(), stopped: false };
  spoken.push(entry);
  playing += 1;
  if (playing > 1) overlaps += 1;
  let finish: () => void = () => undefined;
  const done = new Promise<void>((resolve) => (finish = resolve));
  let over = false;
  const end = () => {
    if (over) return;
    over = true;
    playing -= 1;
    finish();
  };
  window.setTimeout(end, durationMs);
  return {
    durationMs,
    level: () => (over ? 0 : 0.5),
    stop: () => {
      entry.stopped = !over;
      end();
    },
    done,
  };
}

const heard = () => spoken.map((entry) => entry.id);
const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms);

beforeEach(() => {
  vi.useFakeTimers();
  spoken = [];
  playing = 0;
  overlaps = 0;
  voiced = new Set();
  speaker.freeAt = 0;
  reserveSpeech.mockReset();
  reserveSpeech.mockImplementation(({ notice: { id }, enabled }: SpeechRequest) => {
    if (!enabled || voiced.has(id)) return null;
    voiced.add(id);
    return { start: () => line(id) };
  });
  announcer = new Announcer();
  announcer.configure({ enabled: true, locale: 'tr' });
});

afterEach(() => {
  announcer.reset();
  vi.useRealTimers();
});

describe('without a desk Vie on screen (Settings, History, a minimised window)', () => {
  it('speaks all the same, in the current language', async () => {
    announcer.add(notice('1'));
    await pass(SETTLE_MS);
    expect(heard()).toEqual(['1']);
    expect(reserveSpeech).toHaveBeenCalledWith({
      notice: notice('1'),
      locale: 'tr',
      enabled: true,
    });
    announcer.configure({ enabled: true, locale: 'en' });
    announcer.add(notice('2'));
    await pass(LINE_MS + GAP_MS);
    expect(reserveSpeech).toHaveBeenLastCalledWith(expect.objectContaining({ locale: 'en' }));
  });

  it('says simultaneous notices one after the other, the urgent one first', async () => {
    announcer.add(notice('1', 'readyToReview'));
    announcer.add(notice('2', 'question'));
    announcer.add(notice('3', 'permission'));
    await pass(3 * (LINE_MS + GAP_MS) + SETTLE_MS);
    expect(heard()).toEqual(['2', '3', '1']);
    expect(spoken[1]!.at - spoken[0]!.at).toBe(LINE_MS + GAP_MS);
    expect(overlaps).toBe(0);
  });

  it('keeps a notice that comes while another speaks', async () => {
    announcer.add(notice('1'));
    await pass(1_000);
    announcer.add(notice('2'));
    expect(heard()).toEqual(['1']);
    await pass(LINE_MS + GAP_MS);
    expect(heard()).toEqual(['1', '2']);
  });

  it('says a notice once, however often it arrives', async () => {
    announcer.add(notice('1'));
    announcer.add(notice('1'));
    await pass(LINE_MS + GAP_MS);
    announcer.add(notice('1'));
    await pass(LINE_MS + GAP_MS);
    expect(heard()).toEqual(['1']);
  });

  it('never talks for minutes: twenty notices make a few lines, then silence', async () => {
    for (let i = 0; i < 20; i += 1) announcer.add(notice(String(i)));
    await pass(5 * 60_000);
    expect(heard()).toEqual(['0', '1', '2', '3']);
    expect(overlaps).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('waits for the popup window to finish, and gives up on what is old by then', async () => {
    speaker.freeAt = Date.now() + 3_000;
    announcer.add(notice('1'));
    await pass(2_900);
    expect(heard()).toEqual([]);
    await pass(200);
    expect(heard()).toEqual(['1']);

    speaker.freeAt = Date.now() + WAIT_LIMIT_MS + 5_000;
    announcer.add(notice('2'));
    await pass(WAIT_LIMIT_MS + 10_000);
    expect(heard()).toEqual(['1']);
  });

  it('tries again when the speaker is taken at the last moment', async () => {
    reserveSpeech.mockImplementationOnce(({ notice: { id } }: SpeechRequest) => ({
      start: () => {
        if (speaker.freeAt === 0) speaker.freeAt = Date.now() + 1_000;
        return speaker.freeAt > Date.now() ? null : line(id);
      },
    }));
    announcer.add(notice('1'));
    await pass(SETTLE_MS);
    expect(heard()).toEqual([]);
    await pass(1_000);
    expect(heard()).toEqual(['1']);
  });

  it('goes on to the next notice when a recording cannot play', async () => {
    reserveSpeech.mockImplementationOnce(() => ({ start: () => null }));
    announcer.add(notice('broken'));
    announcer.add(notice('2'));
    await pass(SETTLE_MS + GAP_MS);
    expect(heard()).toEqual(['2']);
  });
});

describe('what stops being true', () => {
  it('leaves the queue when its session was answered, and is not said later', async () => {
    announcer.add(notice('1'));
    announcer.add(notice('2'));
    await pass(1_000);
    announcer.retain(({ notice: { id } }) => id !== '2');
    announcer.retain(() => true);
    await pass(2 * LINE_MS);
    expect(heard()).toEqual(['1']);
  });

  it('is not said when it was already over on arrival', async () => {
    announcer.retain(({ notice: { id } }) => id !== '1');
    announcer.add(notice('1'));
    await pass(LINE_MS);
    expect(heard()).toEqual([]);
  });

  it('takes back a line that has not begun', async () => {
    announcer.attach(() => true);
    announcer.add(notice('1'));
    await pass(SETTLE_MS);
    announcer.retain(() => false);
    await pass(CUE_WAIT_MS);
    expect(heard()).toEqual([]);
  });
});

describe('the voice switch', () => {
  it('stops the line and empties the queue at once; nothing comes back with it', async () => {
    announcer.add(notice('1'));
    announcer.add(notice('2'));
    await pass(1_000);
    announcer.configure({ enabled: false, locale: 'tr' });
    expect(spoken[0]!.stopped).toBe(true);
    announcer.configure({ enabled: true, locale: 'tr' });
    await pass(2 * LINE_MS);
    expect(heard()).toEqual(['1']);
    announcer.add(notice('3'));
    await pass(SETTLE_MS);
    expect(heard()).toEqual(['1', '3']);
  });

  it('still lets Vie react, once for notices that come together', async () => {
    const performer = vi.fn(() => true);
    announcer.attach(performer);
    announcer.configure({ enabled: false, locale: 'tr' });
    announcer.add(notice('1', 'readyToReview'));
    announcer.add(notice('2', 'question'));
    await pass(SETTLE_MS);
    expect(performer).toHaveBeenCalledTimes(1);
    expect(performer).toHaveBeenCalledWith(expect.objectContaining({ id: '2' }), null);
  });
});

describe('with a desk Vie on screen', () => {
  it('starts the line on the gesture, and only once', async () => {
    let start: StartLine | null = null;
    announcer.attach((_, begin) => {
      start = begin;
      return true;
    });
    announcer.add(notice('1'));
    await pass(SETTLE_MS + 1_000);
    expect(heard()).toEqual([]);
    expect(start!()!.level()).toBe(0.5);
    expect(start!()).not.toBeNull();
    await pass(CUE_WAIT_MS);
    expect(heard()).toEqual(['1']);
  });

  it('does not lose the line when the gesture never comes', async () => {
    announcer.attach(() => true);
    announcer.add(notice('1'));
    await pass(SETTLE_MS + CUE_WAIT_MS);
    expect(heard()).toEqual(['1']);
  });

  it('keeps speaking when the user leaves the screen, before or during the line', async () => {
    const leave = announcer.attach(() => true);
    announcer.add(notice('1'));
    await pass(SETTLE_MS);
    leave();
    expect(heard()).toEqual(['1']);

    await pass(LINE_MS);
    let shown: Speech | null = null;
    const leaveAgain = announcer.attach((_, begin) => {
      shown = begin!();
      return true;
    });
    announcer.add(notice('2'));
    await pass(GAP_MS + SETTLE_MS);
    shown!.stop();
    leaveAgain();
    expect(spoken[1]).toMatchObject({ id: '2', stopped: false });
  });

  it('speaks at once when Vie cannot show it', async () => {
    announcer.attach(() => false);
    announcer.add(notice('1'));
    await pass(SETTLE_MS);
    expect(heard()).toEqual(['1']);
  });
});

it('a hundred notices in a row leave nothing behind', async () => {
  for (let i = 0; i < 100; i += 1) {
    announcer.add(notice(String(i)));
    await pass(LINE_MS + GAP_MS + SETTLE_MS);
  }
  expect(spoken).toHaveLength(100);
  expect(overlaps).toBe(0);
  expect(vi.getTimerCount()).toBe(0);
});
