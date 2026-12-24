// Vie's voice (KL-014G §1–§2). One approved voice, prerecorded; no speech is generated at runtime.
//
// - Only question, permission and ready-to-review speak. Everything else is silent: plan limits, start,
//   sleep, wake, idles, eggs, interactions.
// - A notification is voiced at most once, in whichever window shows it first (the main window
//   and the popup share this record), and two lines never overlap.
// - In the main window `announcer.ts` decides what is said and when; the popup says its own line.
// - The volume is the user's setting (default 35 %). The user's voice switch turns all of it off.
//   Both also apply to the line that is playing.
//
// The recordings live in a git-ignored folder (licence: local development and testing only). When
// the folder is missing, as in CI and in any distributed build, Vie is simply silent.
import type { PopupKind, ProviderId, Receipt } from '../api/types';
import type { Locale } from '../i18n';
import { getVieSettings, subscribeVieSettings } from './settings';

export type VoiceLine = 'question' | 'permission' | 'review';

interface Envelope {
  durationMs: number;
  fps: number;
  envelope: number[];
}

const FILES = import.meta.glob('../assets/vie/voice-local/*.ogg', {
  query: '?url',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const ENVELOPES =
  Object.values(
    import.meta.glob('../assets/vie/voice-local/voice_envelopes.json', {
      import: 'default',
      eager: true,
    }) as Record<string, Record<string, Envelope>>,
  )[0] ?? {};

export function voiceLine(kind: PopupKind): VoiceLine | null {
  switch (kind) {
    case 'question':
      return 'question';
    case 'permission':
      return 'permission';
    case 'readyToReview':
      return 'review';
    default:
      return null;
  }
}

export function voiceName(locale: Locale, provider: ProviderId, line: VoiceLine): string {
  return `vie_${locale}_${provider}_${line}`;
}

/** Voice file URLs by line name (the file name without its folder and extension). */
const URLS: Record<string, string> = Object.fromEntries(
  Object.entries(FILES).map(([path, url]) => [
    path.slice(path.lastIndexOf('/') + 1, -'.ogg'.length),
    url,
  ]),
);

function fileUrl(name: string): string | undefined {
  return URLS[name];
}

/** True when this build carries the local voice recordings. */
export function hasVoice(): boolean {
  return Object.keys(FILES).length > 0;
}

// ---------------------------------------------------------------- shared once-only record

export const VOICED_KEY = 'klauvie.vie.voiced';
export const SPEAKING_KEY = 'klauvie.vie.speakingUntil';
const VOICED_LIMIT = 64;
/** No line is this long: a claim that ends later (the clock was set back) is ignored. */
const LONGEST_CLAIM_MS = 30_000;
/** A line that never reports its end is given up this long after its length. */
const PLAYBACK_GRACE_MS = 2_000;
/** The length assumed for a recording without an envelope. */
const UNKNOWN_DURATION_MS = 3_000;

function storage(): Storage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function voicedList(): string[] {
  try {
    const parsed: unknown = JSON.parse(storage()?.getItem(VOICED_KEY) ?? '[]');
    return Array.isArray(parsed) ? parsed.filter((r): r is string => typeof r === 'string') : [];
  } catch {
    return [];
  }
}

export function wasVoiced(receipt: Receipt): boolean {
  return voicedList().includes(receipt);
}

/** Records a receipt as voiced (bounded: the oldest entries drop out). */
export function markVoiced(receipt: Receipt): void {
  const list = voicedList().filter((r) => r !== receipt);
  list.push(receipt);
  try {
    storage()?.setItem(VOICED_KEY, JSON.stringify(list.slice(-VOICED_LIMIT)));
  } catch {
    // Storage blocked: the in-window dedup still holds.
  }
}

/** When the line that plays now, in any window, ends (ms); `now` when nothing plays. */
export function speakerFreeAt(now: number): number {
  const until = Number(storage()?.getItem(SPEAKING_KEY) ?? 0);
  return until > now && until - now <= LONGEST_CLAIM_MS ? until : now;
}

/** Claims the speaker until `until` (ms). False while another line, in any window, still plays. */
export function claimSpeaker(now: number, until: number): boolean {
  if (speakerFreeAt(now) > now) return false;
  try {
    storage()?.setItem(SPEAKING_KEY, String(until));
  } catch {
    // ignore
  }
  return true;
}

export function releaseSpeaker(until: number): void {
  const s = storage();
  if (Number(s?.getItem(SPEAKING_KEY) ?? 0) === until) {
    try {
      s?.removeItem(SPEAKING_KEY);
    } catch {
      // ignore
    }
  }
}

// ---------------------------------------------------------------- playback

export interface Speech {
  readonly durationMs: number;
  /** Voice level 0..1 now (from the precomputed envelope), for the mouth. */
  level(): number;
  stop(): void;
  /** Resolves when the line ends, is stopped, or cannot play. */
  readonly done: Promise<void>;
}

export interface SpeechRequest {
  receipt: Receipt;
  kind: PopupKind;
  provider: ProviderId;
  locale: Locale;
  /** The user's voice setting. */
  enabled: boolean;
}

/**
 * Decides now whether this notification will speak, and records it as voiced so no other
 * window or later update speaks it again. Returns the line to start later (at the clip's voice
 * cue), or null for silence.
 */
export function reserveSpeech(request: SpeechRequest): { start: () => Speech | null } | null {
  if (!request.enabled) return null;
  const line = voiceLine(request.kind);
  if (!line) return null;
  const name = voiceName(request.locale, request.provider, line);
  const url = fileUrl(name);
  if (!url || wasVoiced(request.receipt)) return null;
  markVoiced(request.receipt);
  const envelope = ENVELOPES[name];
  return { start: () => playLine(url, envelope) };
}

/**
 * A line the user asked to hear (the preview in Vie's settings). Not tied to a notification, so
 * nothing is recorded as voiced; it still never overlaps another line and stays silent when the
 * voice setting is off or this build carries no recordings.
 */
export function previewSpeech(request: {
  locale: Locale;
  provider: ProviderId;
  line: VoiceLine;
  enabled: boolean;
}): Speech | null {
  if (!request.enabled) return null;
  const name = voiceName(request.locale, request.provider, request.line);
  const url = fileUrl(name);
  return url ? playLine(url, ENVELOPES[name]) : null;
}

/** Plays a recording now. Null while another line plays. A file that cannot play just ends. */
export function playLine(url: string, envelope: Envelope | undefined): Speech | null {
  const durationMs = envelope?.durationMs ?? UNKNOWN_DURATION_MS;
  const now = Date.now();
  const until = now + durationMs + 250;
  if (!claimSpeaker(now, until)) return null;
  const audio = new Audio(url);
  audio.preload = 'auto';
  audio.volume = getVieSettings().volume;
  let finish: () => void = () => undefined;
  const done = new Promise<void>((resolve) => {
    finish = resolve;
  });
  let over = false;
  const end = () => {
    if (over) return;
    over = true;
    audio.removeEventListener('ended', end);
    audio.removeEventListener('error', end);
    window.clearTimeout(watchdog);
    unsubscribe();
    audio.pause();
    // Lets go of the decoded recording now instead of at the next garbage collection.
    audio.removeAttribute('src');
    audio.load();
    releaseSpeaker(until);
    finish();
  };
  const watchdog = window.setTimeout(end, durationMs + PLAYBACK_GRACE_MS);
  const unsubscribe = subscribeVieSettings(() => {
    const { voice, volume } = getVieSettings();
    if (voice) audio.volume = volume;
    else end();
  });
  audio.addEventListener('ended', end);
  audio.addEventListener('error', end);
  audio.play().catch(end);
  return {
    durationMs,
    level: () => {
      if (over || !envelope) return 0;
      const frame = Math.floor(audio.currentTime * envelope.fps);
      return envelope.envelope[frame] ?? 0;
    },
    stop: end,
    done,
  };
}
