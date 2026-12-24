// Vie's personal settings (design/VIE_SETTINGS.md §1–§5). Stored only in this computer's
// localStorage, shared by the main window and the popup window (same origin), applied at once
// without a restart. Nothing here is ever sent anywhere.
import { useSyncExternalStore } from 'react';

export type VieActivity = 'quiet' | 'balanced' | 'playful';
export const VIE_ACTIVITIES: readonly VieActivity[] = ['quiet', 'balanced', 'playful'];

export interface VieSettings {
  /** How Vie addresses the user, in the speech bubble only (never spoken). */
  nickname: string;
  activity: VieActivity;
  /** The master switch of Vie's voice. The topics below only narrow it, they never turn it on. */
  voice: boolean;
  /** Voice lines on questions and permission requests. */
  voiceRequests: boolean;
  voiceReviews: boolean;
  voiceLimits: boolean;
  /** Voice lines in the first setup. */
  voiceSetup: boolean;
  easterEggs: boolean;
  mouseTracking: boolean;
  /** Vie's own reduced-motion switch; the system setting is honoured as well. */
  reducedMotion: boolean;
  /** Off shows the still image instead of the 3D Vie (no WebGL at all). */
  threeD: boolean;
  /** Voice volume, 0..1 (shown as 0–100 %). */
  volume: number;
}

/** What the user can silence on its own. */
export type VoiceTopic = 'voiceRequests' | 'voiceReviews' | 'voiceLimits' | 'voiceSetup';
export const VOICE_TOPICS: readonly VoiceTopic[] = [
  'voiceRequests',
  'voiceReviews',
  'voiceLimits',
  'voiceSetup',
];

export const VIE_SETTINGS_KEY = 'klauvie.vie.settings';
export const DEFAULT_NICKNAME = 'Boss';
export const NICKNAME_MAX = 24;
export const DEFAULT_VOLUME = 0.35;

export const DEFAULT_VIE_SETTINGS: VieSettings = {
  nickname: DEFAULT_NICKNAME,
  activity: 'balanced',
  voice: true,
  voiceRequests: true,
  voiceReviews: true,
  voiceLimits: true,
  voiceSetup: true,
  easterEggs: true,
  mouseTracking: true,
  reducedMotion: false,
  threeD: true,
  volume: DEFAULT_VOLUME,
};

/** A stored volume: a finite number clamped to 0..1, rounded to whole percent; else the default. */
export function cleanVolume(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) return DEFAULT_VOLUME;
  return Math.round(Math.max(0, Math.min(1, value)) * 100) / 100;
}

/**
 * Plain text, one line, at most NICKNAME_MAX characters (counted as code points, so an emoji is
 * never cut in half). Control and formatting characters are removed. Empty returns the default.
 */
export function cleanNickname(value: unknown): string {
  if (typeof value !== 'string') return DEFAULT_NICKNAME;
  const plain = value
    .replace(/[\p{Cc}\p{Cf}\u2028\u2029]/gu, '')
    .replace(/\s+/g, ' ')
    .trim();
  const cut = Array.from(plain).slice(0, NICKNAME_MAX).join('').trim();
  return cut === '' ? DEFAULT_NICKNAME : cut;
}

/** Reads untrusted stored JSON field by field; anything unknown or malformed takes the default. */
export function parseVieSettings(raw: string | null): VieSettings {
  let data: Record<string, unknown> = {};
  try {
    const parsed: unknown = raw ? JSON.parse(raw) : null;
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
      data = parsed as Record<string, unknown>;
    }
  } catch {
    data = {};
  }
  const flag = (key: keyof VieSettings): boolean =>
    typeof data[key] === 'boolean'
      ? (data[key] as boolean)
      : (DEFAULT_VIE_SETTINGS[key] as boolean);
  return {
    nickname: cleanNickname(data['nickname']),
    activity: VIE_ACTIVITIES.includes(data['activity'] as VieActivity)
      ? (data['activity'] as VieActivity)
      : DEFAULT_VIE_SETTINGS.activity,
    voice: flag('voice'),
    voiceRequests: flag('voiceRequests'),
    voiceReviews: flag('voiceReviews'),
    voiceLimits: flag('voiceLimits'),
    voiceSetup: flag('voiceSetup'),
    easterEggs: flag('easterEggs'),
    mouseTracking: flag('mouseTracking'),
    reducedMotion: flag('reducedMotion'),
    threeD: flag('threeD'),
    volume: cleanVolume(data['volume']),
  };
}

const listeners = new Set<() => void>();
let cached: { raw: string | null; value: VieSettings } | null = null;

function readRaw(): string | null {
  try {
    return window.localStorage.getItem(VIE_SETTINGS_KEY);
  } catch {
    return null;
  }
}

export function getVieSettings(): VieSettings {
  const raw = readRaw();
  if (!cached || cached.raw !== raw) cached = { raw, value: parseVieSettings(raw) };
  return cached.value;
}

export function setVieSettings(patch: Partial<VieSettings>): VieSettings {
  const next = parseVieSettings(JSON.stringify({ ...getVieSettings(), ...patch }));
  try {
    window.localStorage.setItem(VIE_SETTINGS_KEY, JSON.stringify(next));
  } catch {
    // Storage full or blocked: the change still applies to this window until it closes.
    cached = { raw: readRaw(), value: next };
  }
  for (const listener of listeners) listener();
  return next;
}

/** Calls `listener` when a setting changes, in this window or the other one. */
export function subscribeVieSettings(listener: () => void): () => void {
  listeners.add(listener);
  // The other window (popup or main) changed it.
  const onStorage = (event: StorageEvent) => {
    if (event.key === VIE_SETTINGS_KEY || event.key === null) listener();
  };
  window.addEventListener('storage', onStorage);
  return () => {
    listeners.delete(listener);
    window.removeEventListener('storage', onStorage);
  };
}

export function useVieSettings(): VieSettings {
  return useSyncExternalStore(subscribeVieSettings, getVieSettings, () => DEFAULT_VIE_SETTINGS);
}
