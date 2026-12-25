import { afterEach, describe, expect, it } from 'vitest';
import type { LimitKind, LimitNoticeView, SessionView } from '../api/types';
import {
  CURSOR_FLIGHT_PX,
  CURSOR_MAX_TURN,
  CURSOR_NEAR_PX,
  IDLE_KINDS,
  IDLE_KIND_CLIP,
  IDLE_TIMINGS,
  NEVER_AUTOMATIC,
  RANDOM_EGGS,
  SLEEP_AFTER_MS,
  canInterrupt,
  cursorGaze,
  cursorNear,
  cursorTurn,
  dashboardMood,
  eggDelayMs,
  eggRetryMs,
  flightOffset,
  idleGapMs,
  idleKinds,
  mayInteractOver,
  nextIdle,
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
  VOICE_TOPICS,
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

  it('keeps what an older version stored and speaks about everything until told otherwise', () => {
    expect(parseVieSettings('{"voice":false,"volume":0.8}')).toEqual({
      ...DEFAULT_VIE_SETTINGS,
      voice: false,
      volume: 0.8,
    });
    for (const topic of VOICE_TOPICS) {
      expect(DEFAULT_VIE_SETTINGS[topic]).toBe(true);
      expect(parseVieSettings(JSON.stringify({ [topic]: false }))[topic]).toBe(false);
    }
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
    awaitsTasks: false,
    ...patch,
  } as SessionView;
}

describe('Vie director', () => {
  it('lets a higher or equal layer interrupt, never a lower one', () => {
    expect(canInterrupt('egg', 'notification')).toBe(true);
    expect(canInterrupt('notification', 'egg')).toBe(false);
    expect(canInterrupt('pending', 'interaction')).toBe(false);
    expect(canInterrupt(null, 'egg')).toBe(true);
  });

  it('orders notifications > interaction > cursor > egg > idle', () => {
    expect(canInterrupt('interaction', 'notification')).toBe(true);
    expect(canInterrupt('cursor', 'interaction')).toBe(true);
    expect(canInterrupt('interaction', 'cursor')).toBe(false);
    expect(canInterrupt('egg', 'cursor')).toBe(true);
    expect(canInterrupt('cursor', 'egg')).toBe(false);
    expect(canInterrupt('idle', 'egg')).toBe(true);
    expect(canInterrupt('egg', 'idle')).toBe(false);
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
      approach: true,
    });
    expect(motionRules(DEFAULT_VIE_SETTINGS, true)).toEqual({
      reduced: true,
      idles: false,
      eggs: false,
      cursor: false,
      approach: false,
    });
    expect(motionRules({ ...DEFAULT_VIE_SETTINGS, activity: 'quiet' }, false)).toMatchObject({
      idles: true,
      eggs: false,
      cursor: true,
      approach: false,
    });
    // Following and eggs are independent settings.
    expect(motionRules({ ...DEFAULT_VIE_SETTINGS, mouseTracking: false }, false)).toMatchObject({
      eggs: true,
      cursor: false,
      approach: false,
    });
  });

  it('plays automatic eggs every 60–120 s (balanced) or 30–60 s (playful), none when quiet', () => {
    expect(eggDelayMs('quiet', () => 0.5)).toBeNull();
    expect(eggDelayMs('balanced', () => 0)).toBe(60_000);
    expect(eggDelayMs('balanced', () => 1)).toBe(120_000);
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

  it('gives every idle gesture its own clock', () => {
    expect(IDLE_TIMINGS).toEqual({
      blink: [3_000, 7_000],
      doubleBlink: [20_000, 40_000],
      breath: [8_000, 15_000],
      bob: [15_000, 30_000],
      tilt: [30_000, 60_000],
    });
    for (const kind of IDLE_KINDS) {
      const [min, max] = IDLE_TIMINGS[kind];
      expect(idleGapMs(kind, 'balanced', () => 0)).toBe(min);
      expect(idleGapMs(kind, 'balanced', () => 1)).toBe(max);
      expect(idleGapMs(kind, 'playful', () => 0)).toBe(min);
      expect(idleGapMs(kind, 'playful', () => 1)).toBe((min + max) / 2);
    }
    expect(IDLE_KIND_CLIP.breath).toBeNull();
    expect(Object.values(IDLE_KIND_CLIP)).not.toContain('A07_Idle_Look');
    expect(nextIdle({ blink: 9, doubleBlink: 5, breath: 7, bob: 8, tilt: 6 }, IDLE_KINDS)).toBe(
      'doubleBlink',
    );
    expect(nextIdle({ blink: 5, doubleBlink: 5, breath: 5, bob: 5, tilt: 5 }, IDLE_KINDS)).toBe(
      'blink',
    );
    const quiet = idleKinds('quiet');
    expect(nextIdle({ blink: 9, doubleBlink: 5, breath: 7, bob: 1, tilt: 6 }, quiet)).toBe(
      'breath',
    );
  });

  it('keeps the curious cursor out of the automatic eggs', () => {
    expect(RANDOM_EGGS).not.toContain('E03_CuriousCursor');
    expect(RANDOM_EGGS).not.toContain('E09_ClickWave');
    expect(RANDOM_EGGS).not.toContain('E10_Tickle');
  });

  it('follows the cursor in stages: eyes anywhere, a turn when near, a short flight', () => {
    const vie = { x: 500, y: 500 };
    expect(cursorGaze({ x: 820, y: 500 }, vie)).toEqual({ x: 1, y: 0 });
    expect(cursorGaze({ x: 500, y: 2_000 }, vie)).toEqual({ x: 0, y: -1 });
    expect(cursorNear({ x: 500 + CURSOR_NEAR_PX, y: 500 }, vie)).toBe(true);
    expect(cursorNear({ x: 500 + CURSOR_NEAR_PX + 1, y: 500 }, vie)).toBe(false);
    expect(cursorTurn({ x: 500 + CURSOR_NEAR_PX, y: 500 }, vie)).toBeCloseTo(CURSOR_MAX_TURN);
    expect(cursorTurn({ x: 500 - 90, y: 500 }, vie)).toBeCloseTo(-CURSOR_MAX_TURN / 2);
    const far = flightOffset({ x: 500 + 300, y: 500 - 400 }, vie);
    expect(Math.hypot(far.x, far.y)).toBeCloseTo(CURSOR_FLIGHT_PX);
    expect(far.x / far.y).toBeCloseTo(300 / -400);
    expect(flightOffset({ x: 530, y: 540 }, vie)).toEqual({ x: 30, y: 40 });
    expect(flightOffset(vie, vie)).toEqual({ x: 0, y: 0 });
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
    expect(noticeEntry('limitWarning').enter).toBe('A02_NotificationPull_In');
    expect(noticeEntry('limitReached')).toEqual({ enter: 'A05_Depleted' });
    expect(noticeEntry('limitRenewed')).toEqual({ enter: 'R01_ReadyToReview' });
    for (const kind of [
      'question',
      'permission',
      'otherAttention',
      'readyToReview',
      'limitWarning',
      'limitReached',
      'limitRenewed',
    ] as const) {
      const clips = Object.values(noticeEntry(kind));
      for (const never of NEVER_AUTOMATIC) expect(clips).not.toContain(never);
    }
  });
});

describe('Vie voice', () => {
  const limit = (kind: LimitKind, used: number): LimitNoticeView => ({
    kind,
    provider: 'codex',
    account: null,
    periodMinutes: 300,
    used,
    resetsAt: null,
  });

  it('has a line for what needs the user and for a finished answer', () => {
    expect(voiceLine({ kind: 'question', limit: null })).toBe('question');
    expect(voiceLine({ kind: 'permission', limit: null })).toBe('permission');
    expect(voiceLine({ kind: 'readyToReview', limit: null })).toBe('review');
    expect(voiceLine({ kind: 'otherAttention', limit: null })).toBeNull();
    expect(voiceName('tr', 'codex', 'review')).toBe('vie_tr_codex_review');
  });

  it.each([
    ['limitWarning', 7_500, 'limit_75'],
    ['limitWarning', 8_999, 'limit_75'],
    ['limitWarning', 9_000, 'limit_90'],
    ['limitWarning', 9_999, 'limit_90'],
    ['limitReached', 10_000, 'limit_reached'],
    ['limitRenewed', 100, 'limit_renewed'],
  ] as const)('picks the limit line from the reported share: %s at %i', (kind, used, line) => {
    expect(voiceLine({ kind, limit: limit(kind, used) })).toBe(line);
  });

  it('stays silent when the voice is off or the kind has no line', () => {
    const notice = { id: 'r1', provider: 'claude', kind: 'question', limit: null } as const;
    expect(reserveSpeech({ notice, locale: 'en', enabled: false })).toBeNull();
    expect(
      reserveSpeech({ notice: { ...notice, kind: 'otherAttention' }, locale: 'en', enabled: true }),
    ).toBeNull();
    expect(wasVoiced('r1')).toBe(false);
  });

  it('never voices a notification twice', () => {
    markVoiced('r2');
    expect(wasVoiced('r2')).toBe(true);
    expect(
      reserveSpeech({
        notice: { id: 'r2', kind: 'question', provider: 'claude', limit: null },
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
