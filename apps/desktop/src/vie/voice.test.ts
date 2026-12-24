import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { setVieSettings } from './settings';
import { mayHear, playingLine, playLine, SPEAKING_KEY, speakerFreeAt } from './voice';

class FakeAudio extends EventTarget {
  static last: FakeAudio;
  static refuse = false;
  volume = 1;
  currentTime = 0;
  preload = '';
  pause = vi.fn();
  load = vi.fn();
  removeAttribute = vi.fn();
  constructor(readonly src: string) {
    super();
    FakeAudio.last = this;
  }
  play() {
    return FakeAudio.refuse ? Promise.reject(new Error('refused')) : Promise.resolve();
  }
}

const ENVELOPE = { durationMs: 1_000, fps: 2, envelope: [0.2, 0.8] };

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('Audio', FakeAudio);
  window.localStorage.clear();
  FakeAudio.refuse = false;
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('a playing line', () => {
  it('holds the speaker until it ends, then lets everything go', async () => {
    const line = playLine('a.ogg', ENVELOPE)!;
    expect(FakeAudio.last.volume).toBe(0.35);
    expect(playLine('b.ogg', ENVELOPE)).toBeNull();
    FakeAudio.last.currentTime = 0.6;
    expect(line.level()).toBe(0.8);
    FakeAudio.last.dispatchEvent(new Event('ended'));
    await line.done;
    expect(line.level()).toBe(0);
    expect(FakeAudio.last.removeAttribute).toHaveBeenCalledWith('src');
    expect(window.localStorage.getItem(SPEAKING_KEY)).toBeNull();
    expect(vi.getTimerCount()).toBe(0);
  });

  it('ends when its own topic is switched off, not when another one is', async () => {
    const line = playLine('a.ogg', ENVELOPE, 'voiceLimits')!;
    setVieSettings({ voiceReviews: false });
    expect(FakeAudio.last.pause).not.toHaveBeenCalled();
    setVieSettings({ voiceLimits: false });
    await line.done;
    expect(FakeAudio.last.pause).toHaveBeenCalled();
  });

  it('hears a topic only with the voice on, a sample whatever the topics say', () => {
    setVieSettings({ voiceReviews: false });
    expect(mayHear('voiceReviews')).toBe(false);
    expect(mayHear('voiceRequests')).toBe(true);
    expect(mayHear(null)).toBe(true);
    setVieSettings({ voice: false });
    expect(mayHear('voiceRequests')).toBe(false);
    expect(mayHear(null)).toBe(false);
  });

  it('can be joined by a Vie that comes later, which cannot cut it', () => {
    expect(playingLine()).toBeNull();
    const line = playLine('a.ogg', ENVELOPE)!;
    FakeAudio.last.currentTime = 0.6;
    const joined = playingLine()!;
    expect(joined.level()).toBe(0.8);
    joined.stop();
    expect(FakeAudio.last.pause).not.toHaveBeenCalled();
    line.stop();
    expect(playingLine()).toBeNull();
  });

  it('follows the volume at once, and the voice switch ends it', async () => {
    const line = playLine('a.ogg', ENVELOPE)!;
    setVieSettings({ volume: 0.8 });
    expect(FakeAudio.last.volume).toBe(0.8);
    setVieSettings({ voice: false });
    await line.done;
    expect(FakeAudio.last.pause).toHaveBeenCalled();
    expect(window.localStorage.getItem(SPEAKING_KEY)).toBeNull();
  });

  it.each([
    ['a missing or corrupt file', () => FakeAudio.last.dispatchEvent(new Event('error'))],
    ['a playback that never ends', () => vi.advanceTimersByTime(10_000)],
  ])('ends quietly on %s', async (_, happen) => {
    const line = playLine('a.ogg', ENVELOPE)!;
    happen();
    await line.done;
    expect(speakerFreeAt(Date.now())).toBe(Date.now());
  });

  it('ends quietly when the system refuses to play', async () => {
    FakeAudio.refuse = true;
    await playLine('a.ogg', undefined)!.done;
    expect(window.localStorage.getItem(SPEAKING_KEY)).toBeNull();
  });
});

it('ignores a claim from the far future or a broken one', () => {
  for (const claim of [String(Date.now() + 3_600_000), 'x', '']) {
    window.localStorage.setItem(SPEAKING_KEY, claim);
    expect(speakerFreeAt(Date.now())).toBe(Date.now());
  }
});
