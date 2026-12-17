import { afterEach, describe, expect, it } from 'vitest';
import type { SessionView } from '../api/types';
import {
  NEVER_AUTOMATIC,
  SLEEP_AFTER_MS,
  canInterrupt,
  dashboardMood,
  eggDelayMs,
  eggRetryMs,
  idleDelayMs,
  mayInteractOver,
  motionRules,
  noticeEntry,
  pickEgg,
} from './director';
import {
  DEFAULT_NICKNAME,
  DEFAULT_VIE_SETTINGS,
  DEFAULT_VOLUME,
  NICKNAME_MAX,
  VIE_SETTINGS_KEY,
  cleanNickname,
  cleanVolume,
  getVieSettings,
  parseVieSettings,
  setVieSettings,
} from './settings';
import {
  SPEAKING_KEY,
  VOICED_KEY,
  claimSpeaker,
  markVoiced,
  releaseSpeaker,
  reserveSpeech,
  voiceLine,
  voiceName,
  wasVoiced,
} from './voice';

afterEach(() => window.localStorage.clear());

describe('Vie settings', () => {
  it('keeps a nickname plain, one line and short', () => {
    expect(cleanNickname('  Ada \n Lovelace ')).toBe('Ada Lovelace');
    expect(cleanNickname('a\u0000b\u200ec')).toBe('abc');
    expect(cleanNickname('')).toBe(DEFAULT_NICKNAME);
    expect(cleanNickname(42)).toBe(DEFAULT_NICKNAME);
    expect(Array.from(cleanNickname('🐱'.repeat(40)))).toHaveLength(NICKNAME_MAX);
  });

  it('reads untrusted stored data field by field', () => {
    expect(parseVieSettings(null)).toEqual(DEFAULT_VIE_SETTINGS);
    expect(parseVieSettings('not json')).toEqual(DEFAULT_VIE_SETTINGS);
    expect(parseVieSettings('[1,2]')).toEqual(DEFAULT_VIE_SETTINGS);
    expect(
      parseVieSettings('{"activity":"wild","voice":"yes","threeD":false,"nickname":"Can"}'),
    ).toEqual({ ...DEFAULT_VIE_SETTINGS, nickname: 'Can', threeD: false });
  });

  it('keeps the volume a number from 0 to 1, 35% when unknown', () => {
    expect(DEFAULT_VIE_SETTINGS.volume).toBe(DEFAULT_VOLUME);
    expect(DEFAULT_VOLUME).toBe(0.35);
    expect(cleanVolume(0.456)).toBe(0.46);
    expect(cleanVolume(3)).toBe(1);
    expect(cleanVolume(-1)).toBe(0);
    expect(cleanVolume('0.5')).toBe(DEFAULT_VOLUME);
    expect(cleanVolume(Number.NaN)).toBe(DEFAULT_VOLUME);
    expect(parseVieSettings('{"volume":0.8}').volume).toBe(0.8);
    expect(parseVieSettings('{"volume":"loud"}').volume).toBe(DEFAULT_VOLUME);
  });

  it('stores changes locally and reads them back', () => {
    setVieSettings({ activity: 'quiet', nickname: '  Deniz ' });
    expect(getVieSettings()).toMatchObject({ activity: 'quiet', nickname: 'Deniz' });
    expect(JSON.parse(window.localStorage.getItem(VIE_SETTINGS_KEY) ?? '{}')).toMatchObject({
      activity: 'quiet',
    });
  });
});

function session(patch: Partial<SessionView>): SessionView {
  return {
    provider: 'claude',
    sessionId: 's',
    projectName: 'p',
    workspace: null,
    configurationId: null,
    state: { kind: 'activityObserved' },
    lifecycle: 'observed',
    lastSeenAt: 1_000,
    stateChangedAt: 1_000,
    lastActivity: null,
    freshness: 'liveVerified',
    unreadNotifications: 0,
    activeNotifications: 0,
    agents: [],
    ...patch,
  } as SessionView;
}

describe('Vie director', () => {
  it('lets a higher or equal layer interrupt, never a lower one', () => {
    expect(canInterrupt('egg', 'idle')).toBe(true);
    expect(canInterrupt('egg', 'notification')).toBe(true);
    expect(canInterrupt('notification', 'egg')).toBe(false);
    expect(canInterrupt('pending', 'interaction')).toBe(false);
    expect(canInterrupt(null, 'egg')).toBe(true);
  });

  it('derives the mood only from live sessions', () => {
    const now = 10_000;
    expect(dashboardMood([], now)).toBe('sleep');
    expect(
      dashboardMood(
        [
          session({
            freshness: 'lastKnown',
            state: { kind: 'needsAttention', attention: 'question' },
          }),
        ],
        now,
      ),
    ).toBe('sleep');
    expect(
      dashboardMood([session({ state: { kind: 'needsAttention', attention: 'permission' } })], now),
    ).toBe('pending');
    expect(dashboardMood([session({ lastSeenAt: now - 1_000 })], now)).toBe('idle');
    expect(dashboardMood([session({ lastSeenAt: now - SLEEP_AFTER_MS })], now)).toBe('sleep');
    expect(dashboardMood([session({ lifecycle: 'ended', lastSeenAt: now })], now)).toBe('sleep');
  });

  it('reduced motion and quiet mode switch off the random fun', () => {
    expect(motionRules(DEFAULT_VIE_SETTINGS, false)).toEqual({
      reduced: false,
      idles: true,
      eggs: true,
      cursor: true,
    });
    expect(motionRules(DEFAULT_VIE_SETTINGS, true)).toEqual({
      reduced: true,
      idles: false,
      eggs: false,
      cursor: false,
    });
    expect(motionRules({ ...DEFAULT_VIE_SETTINGS, activity: 'quiet' }, false)).toMatchObject({
      idles: false,
      eggs: false,
    });
  });

  it('plays automatic eggs every 2–5 min (balanced) or 30–60 s (playful), none when quiet', () => {
    expect(eggDelayMs('quiet', () => 0.5)).toBeNull();
    expect(eggDelayMs('balanced', () => 0)).toBe(120_000);
    expect(eggDelayMs('balanced', () => 1)).toBe(300_000);
    expect(eggDelayMs('playful', () => 0)).toBe(30_000);
    expect(eggDelayMs('playful', () => 1)).toBe(60_000);
    expect(eggRetryMs(() => 0)).toBe(30_000);
    expect(eggRetryMs(() => 1)).toBe(60_000);
  });

  it('lets the user interact over everything but a notification', () => {
    expect(mayInteractOver(null)).toBe(true);
    expect(mayInteractOver('pending')).toBe(true);
    expect(mayInteractOver('egg')).toBe(true);
    expect(mayInteractOver('wake')).toBe(true);
    expect(mayInteractOver('notification')).toBe(false);
  });

  it('waits long between idle gestures', () => {
    expect(idleDelayMs('balanced', () => 0)).toBe(25_000);
    expect(idleDelayMs('playful', () => 1)).toBe(30_000);
  });

  it('never repeats the last egg and plays none when nothing fits', () => {
    expect(pickEgg([], () => 0)).toBeUndefined();
    expect(pickEgg(['E01_Heart', 'E08_StarPlay'], () => 0, 'E01_Heart')).toBe('E08_StarPlay');
    expect(pickEgg(['E01_Heart'], () => 0, 'E01_Heart')).toBe('E01_Heart');
  });

  it('maps notifications to their animation; review is never a celebration', () => {
    expect(noticeEntry('question').enter).toBe('A02_NotificationPull_In');
    expect(noticeEntry('otherAttention').enter).toBe('A02_NotificationPull_In');
    expect(noticeEntry('permission').enter).toBe('A04_Thinking_In');
    expect(noticeEntry('readyToReview')).toEqual({ enter: 'R01_ReadyToReview' });
    for (const kind of ['question', 'permission', 'otherAttention', 'readyToReview'] as const) {
      const clips = Object.values(noticeEntry(kind));
      for (const never of NEVER_AUTOMATIC) expect(clips).not.toContain(never);
    }
  });
});

describe('Vie voice', () => {
  it('speaks only for question, permission and ready-to-review', () => {
    expect(voiceLine('question')).toBe('question');
    expect(voiceLine('permission')).toBe('permission');
    expect(voiceLine('readyToReview')).toBe('review');
    expect(voiceLine('otherAttention')).toBeNull();
    expect(voiceName('tr', 'codex', 'review')).toBe('vie_tr_codex_review');
  });

  it('stays silent when the voice is off or the kind has no line', () => {
    const base = { receipt: 'r1', provider: 'claude', locale: 'en' } as const;
    expect(reserveSpeech({ ...base, kind: 'question', enabled: false })).toBeNull();
    expect(reserveSpeech({ ...base, kind: 'otherAttention', enabled: true })).toBeNull();
    expect(wasVoiced('r1')).toBe(false);
  });

  it('never voices a notification twice', () => {
    markVoiced('r2');
    expect(wasVoiced('r2')).toBe(true);
    expect(
      reserveSpeech({
        receipt: 'r2',
        kind: 'question',
        provider: 'claude',
        locale: 'en',
        enabled: true,
      }),
    ).toBeNull();
  });

  it('keeps the voiced record bounded', () => {
    for (let i = 0; i < 100; i += 1) markVoiced(`r${i}`);
    const list = JSON.parse(window.localStorage.getItem(VOICED_KEY) ?? '[]') as string[];
    expect(list).toHaveLength(64);
    expect(wasVoiced('r99')).toBe(true);
    expect(wasVoiced('r0')).toBe(false);
  });

  it('never lets two lines overlap, across windows', () => {
    expect(claimSpeaker(1_000, 4_000)).toBe(true);
    expect(claimSpeaker(2_000, 5_000)).toBe(false);
    expect(claimSpeaker(4_001, 7_000)).toBe(true);
    releaseSpeaker(7_000);
    expect(window.localStorage.getItem(SPEAKING_KEY)).toBeNull();
  });
});
