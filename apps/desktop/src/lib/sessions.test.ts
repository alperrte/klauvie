import { describe, expect, it } from 'vitest';

import { i18nFor } from '../i18n';
import { MINUTE, NOW, dashboard, notification, session } from '../test/factories';
import {
  agentName,
  byUrgency,
  cardTime,
  currentSessions,
  belongsOnDesk,
  deskNotes,
  drawerTime,
  historySessions,
  isCurrent,
  isStillWaiting,
  lastKnownLabel,
  matchesSearch,
  notificationStatus,
  projectGroups,
  providerTotals,
  sessionKey,
  sessionName,
  sessionLabel,
  sessionStatus,
  statusSentence,
  waitingTotal,
} from './sessions';

const tr = i18nFor('tr');

describe('sessionStatus', () => {
  it('maps the domain state to a UI status', () => {
    expect(sessionStatus(session(), NOW)).toBe('permission');
    expect(
      sessionStatus(session({ state: { kind: 'needsAttention', attention: 'question' } }), NOW),
    ).toBe('question');
    expect(
      sessionStatus(session({ state: { kind: 'needsAttention', attention: 'other' } }), NOW),
    ).toBe('attention');
    expect(sessionStatus(session({ state: { kind: 'readyToReview' } }), NOW)).toBe('review');
    expect(sessionStatus(session({ state: { kind: 'activityObserved' } }), NOW)).toBe('activity');
    expect(sessionStatus(session({ state: { kind: 'unknown' } }), NOW)).toBe('unknown');
  });

  it('shows an ended session as ended whatever its last state', () => {
    expect(sessionStatus(session({ lifecycle: 'ended' }), NOW)).toBe('ended');
  });
});

describe('running subagents', () => {
  const en = i18nFor('en');
  const busy = session({
    state: { kind: 'activityObserved' },
    agents: [
      { kind: 'subagent', name: 'Explore' },
      { kind: 'workflow', name: null },
    ],
  });

  it('keeps a paused main turn with agents in flight out of review', () => {
    expect(sessionStatus(busy, NOW)).toBe('agents');
    expect(sessionLabel(tr, busy, NOW)).toBe('2 alt ajan çalışıyor');
    expect(sessionLabel(en, busy, NOW)).toBe('2 subagents running');
    expect(statusSentence(en, busy, NOW)).toMatch(/isn't ready to review yet/);
  });

  it('lets a pending question win over running agents', () => {
    const waiting = { ...busy, state: { kind: 'needsAttention', attention: 'question' } } as const;
    expect(sessionStatus(waiting, NOW)).toBe('question');
  });

  it('names agents as received and falls back to their kind', () => {
    expect(busy.agents.map((agent) => agentName(en, agent))).toEqual(['Explore', 'Workflow']);
    expect(agentName(tr, { kind: 'cloudSession', name: null })).toBe('Bulut oturumu');
  });

  it('speaks in the past tense after a restart', () => {
    expect(sessionLabel(tr, { ...busy, freshness: 'lastKnown' }, NOW)).toBe(
      'Yeniden başlatmadan önce: alt ajanlar çalışıyordu',
    );
  });
});

describe('background work', () => {
  const en = i18nFor('en');
  const busy = session({ state: { kind: 'activityObserved' }, awaitsTasks: true });
  const review = notification({ kind: { kind: 'readyToReview' }, priority: 'p2' });

  it('keeps a paused main turn that waits for it out of review', () => {
    expect(sessionStatus(busy, NOW)).toBe('tasks');
    expect(sessionLabel(tr, busy, NOW)).toBe('Arka planda iş sürüyor');
    expect(sessionLabel(en, busy, NOW)).toBe('Background work running');
    expect(statusSentence(en, busy, NOW)).toMatch(/isn't ready to review yet/);
    expect(sessionLabel(en, { ...busy, freshness: 'lastKnown' }, NOW)).toMatch(/^Before the/);
  });

  it('gives way to agents, to what needs the user and to a long silence', () => {
    const agents = [{ kind: 'subagent' as const, name: null }];
    expect(sessionStatus({ ...busy, agents }, NOW)).toBe('agents');
    expect(sessionStatus({ ...busy, state: { kind: 'readyToReview' } }, NOW)).toBe('review');
    expect(sessionStatus({ ...busy, lastSeenAt: NOW - 30 * MINUTE }, NOW)).toBe('quiet');
  });

  it('takes back the review note of a session that works again, and of no other', () => {
    expect(belongsOnDesk(review, busy)).toBe(false);
    expect(belongsOnDesk(review, { ...busy, state: { kind: 'readyToReview' } })).toBe(true);
    expect(belongsOnDesk(review, { ...busy, lifecycle: 'ended' })).toBe(true);
    expect(belongsOnDesk(review, { ...busy, freshness: 'lastKnown' })).toBe(true);
    expect(belongsOnDesk(review, undefined)).toBe(true);
  });
});

describe('a stopped turn', () => {
  const en = i18nFor('en');
  const stopped = session({ state: { kind: 'stopped' } });
  const withAgent = { ...stopped, agents: [{ kind: 'subagent', name: 'Explore' }] } as const;

  it('is shown as stopped, never as waiting, ready or working', () => {
    expect(sessionStatus(stopped, NOW)).toBe('stopped');
    expect(sessionLabel(tr, stopped, NOW)).toBe('Durduruldu');
    expect(sessionLabel(en, stopped, NOW)).toBe('Stopped');
    expect(cardTime(tr, stopped, NOW).text).toBe('12 dk önce');
  });

  it('does not count its open subagents as finished', () => {
    const view = { ...withAgent, agents: [...withAgent.agents] };
    expect(sessionStatus(view, NOW)).toBe('stopped');
    expect(statusSentence(en, view, NOW)).toMatch(/no report that its subagents finished/);
  });

  it('closes the note of the question it interrupted, and keeps the notification', () => {
    const note = notification();
    expect(belongsOnDesk(note, stopped)).toBe(false);
    expect(note.dismissedAt).toBeNull();
  });

  it('moves to the history in the past tense after a restart', () => {
    const past = { ...stopped, freshness: 'lastKnown' } as const;
    expect(sessionLabel(tr, past, NOW)).toBe('Yeniden başlatmadan önce: durdurulmuştu');
  });
});

describe('a silent session', () => {
  const en = i18nFor('en');
  const quietAt = (minutes: number, overrides = {}) =>
    session({
      state: { kind: 'activityObserved' },
      lastSeenAt: NOW - minutes * MINUTE,
      ...overrides,
    });
  const agents = [{ kind: 'subagent' as const, name: null }];

  it('stops looking at work after 30 minutes without an event', () => {
    expect(sessionStatus(quietAt(29), NOW)).toBe('activity');
    expect(sessionStatus(quietAt(30), NOW)).toBe('quiet');
    expect(sessionStatus(quietAt(29, { agents }), NOW)).toBe('agents');
    expect(sessionStatus(quietAt(30, { agents }), NOW)).toBe('quiet');
    expect(cardTime(tr, quietAt(45), NOW).text).toBe('son olay 45 dk önce');
  });

  it('never claims the work finished', () => {
    expect(statusSentence(en, quietAt(45), NOW)).toMatch(/doesn't mean the task finished/);
    expect(statusSentence(en, quietAt(45, { agents }), NOW)).toMatch(/can't tell/);
    expect(isCurrent(quietAt(45))).toBe(true);
  });

  it('leaves a waiting, finished or stopped session as it is', () => {
    const old = { lastSeenAt: NOW - 600 * MINUTE };
    expect(sessionStatus(session(old), NOW)).toBe('permission');
    expect(sessionStatus(session({ ...old, state: { kind: 'readyToReview' } }), NOW)).toBe(
      'review',
    );
    expect(sessionStatus(session({ ...old, state: { kind: 'stopped' } }), NOW)).toBe('stopped');
  });
});

describe('lastKnownLabel', () => {
  it('speaks in the past tense only for LastKnown sessions', () => {
    expect(lastKnownLabel(tr, session(), NOW)).toBeUndefined();
    expect(lastKnownLabel(tr, session({ freshness: 'lastKnown' }), NOW)).toBe(
      'Yeniden başlatmadan önce: izin bekliyordu',
    );
    expect(
      lastKnownLabel(
        tr,
        session({ freshness: 'lastKnown', state: { kind: 'readyToReview' } }),
        NOW,
      ),
    ).toBe('Yeniden başlatmadan önce: incelemeye hazırdı');
  });
});

describe('statusSentence', () => {
  it('never claims success for a stop', () => {
    const sentence = statusSentence(tr, session({ state: { kind: 'readyToReview' } }), NOW);
    expect(sentence).toContain('başarıyla bittiği anlamına gelmez');
  });

  it('says that work goes on behind a question', () => {
    const asking = { state: { kind: 'needsAttention', attention: 'question' } } as const;
    expect(statusSentence(tr, session(asking), NOW)).toContain('yanıtını bekliyor');
    expect(statusSentence(tr, session({ ...asking, awaitsTasks: true }), NOW)).toBe(
      'Ajan sana bir soru sordu. Arka planda başlattığı iş hâlâ sürüyor.',
    );
  });

  it('names the activity category and says it is not live', () => {
    const sentence = statusSentence(
      tr,
      session({
        state: { kind: 'activityObserved' },
        lastActivity: { category: 'fileEdit', toolName: 'Write', at: NOW },
      }),
      NOW,
    );
    expect(sentence).toBe(
      'Bu oturumda en son dosya düzenleme görüldü. Ajanın şu an çalıştığını göstermez.',
    );
  });
});

describe('cardTime (single-time rule)', () => {
  it('shows the waiting duration for a live P1 session', () => {
    const time = cardTime(tr, session(), NOW);
    expect(time.text).toBe('12 dk');
    expect(time.title).toMatch(/^Bu durumda geçen süre · başlangıç /);
  });

  it('falls back to lastSeenAt when the state change time is unknown', () => {
    const time = cardTime(tr, session({ stateChangedAt: null, lastSeenAt: NOW - 3 * MINUTE }), NOW);
    expect(time.text).toBe('3 dk');
  });

  it('shows relative times for review, activity, LastKnown and ended', () => {
    expect(cardTime(tr, session({ state: { kind: 'readyToReview' } }), NOW).text).toBe(
      '12 dk önce',
    );
    expect(
      cardTime(
        tr,
        session({
          state: { kind: 'activityObserved' },
          lastActivity: { category: 'search', toolName: null, at: NOW - 2 * MINUTE },
        }),
        NOW,
      ).text,
    ).toBe('2 dk önce');
    expect(
      cardTime(tr, session({ freshness: 'lastKnown', lastSeenAt: NOW - 30 * MINUTE }), NOW).text,
    ).toBe('30 dk önce');
    expect(cardTime(tr, session({ lifecycle: 'ended' }), NOW).text).toBe('12 dk önce');
  });

  it('labels an unknown state with its last event', () => {
    expect(cardTime(tr, session({ state: { kind: 'unknown' } }), NOW).text).toBe(
      'son olay 12 dk önce',
    );
  });
});

describe('drawerTime', () => {
  it('gives a duration and start for live waiting sessions only', () => {
    expect(drawerTime(tr, session(), NOW)).toMatch(/^12 dk · başlangıç \d\d:\d\d$/);
    expect(drawerTime(tr, session({ freshness: 'lastKnown' }), NOW)).toMatch(
      /^Başlangıç \d\d:\d\d$/,
    );
    expect(drawerTime(tr, session({ state: { kind: 'readyToReview' } }), NOW)).toMatch(
      /^Başlangıç /,
    );
  });
});

describe('sessionName', () => {
  it("prefers the user's name, then the provider's title, then the number, never an id", () => {
    const en = i18nFor('en');
    expect(sessionName(en, session({ number: 2 }))).toBe('Session 2');
    expect(sessionName(tr, session({ number: 2 }))).toBe('Oturum 2');
    expect(sessionName(tr, session({ number: 2, title: 'Fix login' }))).toBe('Fix login');
    expect(sessionName(tr, session({ number: 2, title: 'Fix login', name: 'Ödeme akışı' }))).toBe(
      'Ödeme akışı',
    );
    expect(sessionName(en, session({ number: null }))).toBe('Session');
    expect(sessionName(tr, session({ number: 1200 }))).toBe('Oturum 1.200');
  });
});

describe('deskNotes', () => {
  it('keeps unread notes only, one per session, P1 first and newest first', () => {
    const older = notification({ sessionId: 's1', createdAt: NOW - 30 * MINUTE });
    const newer = notification({ sessionId: 's2', createdAt: NOW - 5 * MINUTE });
    const review = notification({
      sessionId: 's3',
      kind: { kind: 'readyToReview' },
      priority: 'p2',
      createdAt: NOW - MINUTE,
    });
    const read = notification({ sessionId: 's4', readAt: NOW });
    const dismissed = notification({ sessionId: 's5', dismissedAt: NOW });
    const sameSessionP2 = notification({
      sessionId: 's1',
      kind: { kind: 'readyToReview' },
      priority: 'p2',
      createdAt: NOW,
    });
    const desk = deskNotes([review, newer, read, dismissed, sameSessionP2, older]);
    expect(desk.notes.map((n) => n.receipt)).toEqual([
      newer.receipt,
      older.receipt,
      review.receipt,
    ]);
    expect(desk.rest).toBe(0);
  });

  it('shows at most three notes and counts the rest', () => {
    const items = Array.from({ length: 5 }, (_, index) =>
      notification({
        sessionId: `s${index}`,
        kind: { kind: 'readyToReview' },
        priority: 'p2',
        createdAt: NOW - index * MINUTE,
      }),
    );
    const desk = deskNotes(items, true);
    expect(desk.notes).toHaveLength(3);
    expect(desk.notes[0]?.sessionId).toBe('s0');
    expect(desk.rest).toBe(2);
    expect(desk.restIsLowerBound).toBe(true);
  });

  it('orders equal times by receipt as 64-bit values', () => {
    const a = notification({ sessionId: 'x', receipt: '9007199254740993', priority: 'p2' });
    const b = notification({ sessionId: 'y', receipt: '9007199254740992', priority: 'p2' });
    expect(deskNotes([b, a]).notes.map((n) => n.sessionId)).toEqual(['x', 'y']);
  });
});

describe('deskNotes with resolved sessions', () => {
  const ready = { kind: 'readyToReview' } as const;
  const index = (...items: ReturnType<typeof session>[]) =>
    new Map(items.map((item) => [sessionKey(item), item]));

  it('does not present a resolved unread P1 as a waiting question, and keeps the history', () => {
    const resolved = session({ sessionId: 'r1', state: ready });
    const stale = notification({
      sessionId: 'r1',
      kind: { kind: 'needsAttention', attention: 'question' },
    });
    const items = [stale];
    const desk = deskNotes(items, false, index(resolved));
    expect(desk.notes).toEqual([]);
    expect(isStillWaiting(stale, resolved)).toBe(false);
    // The notification itself is untouched: still unread, not dismissed.
    expect(items[0]).toMatchObject({ readAt: null, dismissedAt: null });
  });

  it("lets the same session's newer review note take the desk spot", () => {
    const resolved = session({ sessionId: 'r2', state: ready });
    const stale = notification({
      sessionId: 'r2',
      kind: { kind: 'needsAttention', attention: 'permission' },
      createdAt: NOW - 20 * MINUTE,
    });
    const review = notification({
      sessionId: 'r2',
      kind: ready,
      priority: 'p2',
      createdAt: NOW - 18 * MINUTE,
    });
    const desk = deskNotes([stale, review], false, index(resolved));
    expect(desk.notes.map((n) => n.receipt)).toEqual([review.receipt]);
  });

  it('orders current waiting, current P2, then last known, each newest first', () => {
    const review = { kind: 'readyToReview' } as const;
    const lastKnown = (sessionId: string) =>
      session({ sessionId, freshness: 'lastKnown', lastSeenAt: NOW - 60 * MINUTE });
    const sessions = index(
      session({ sessionId: 'p1-old' }),
      session({ sessionId: 'p1-new' }),
      session({ sessionId: 'p2-new', state: review }),
      lastKnown('lk-p1-old'),
      lastKnown('lk-p1-new'),
      lastKnown('lk-p2'),
    );
    const note = (sessionId: string, minutes: number, p2 = false) =>
      notification({
        sessionId,
        createdAt: NOW - minutes * MINUTE,
        ...(p2 ? { kind: review, priority: 'p2' as const } : {}),
      });
    const items = [
      note('lk-p1-old', 600),
      note('p1-old', 20),
      note('lk-p2', 30, true),
      note('p2-new', 1, true),
      note('lk-p1-new', 90),
      note('p1-new', 3),
    ];
    const desk = deskNotes(items, false, sessions);
    expect(desk.notes.map((n) => n.sessionId)).toEqual(['p1-new', 'p1-old', 'p2-new']);
    expect(desk.rest).toBe(3);
    const all = deskNotes(items.slice(0, 6), false, sessions);
    expect(all.rest + all.notes.length).toBe(6);
  });

  it('keeps a read P1 on the desk while its session still waits, and only then', () => {
    const waiting = session({ sessionId: 'w' });
    const moved = session({ sessionId: 'm', state: ready });
    const before = session({ sessionId: 'b', freshness: 'lastKnown' });
    const readP1 = (sessionId: string) =>
      notification({
        sessionId,
        kind: { kind: 'needsAttention', attention: 'question' },
        readAt: NOW,
      });
    const readReview = notification({
      sessionId: 'w',
      kind: ready,
      priority: 'p2',
      readAt: NOW,
      createdAt: NOW + MINUTE,
    });
    const items = [readP1('w'), readP1('m'), readP1('b'), readP1('gone'), readReview];
    const desk = deskNotes(items, false, index(waiting, moved, before));
    // Read is not answered: the waiting session keeps its note. A session that moved on, one from
    // the previous run, an unknown one and a read P2 do not.
    expect(desk.notes.map((n) => n.sessionId)).toEqual(['w']);
    expect(desk.notes[0]?.kind.kind).toBe('needsAttention');
    expect(belongsOnDesk(readP1('w'), waiting)).toBe(true);
    expect(belongsOnDesk({ ...readP1('w'), dismissedAt: NOW }, waiting)).toBe(false);
    // Without sessions nothing proves a wait, so only unread notes count.
    expect(deskNotes(items).notes).toEqual([]);
  });

  it('puts a last known P1 behind a current P1 and a current P2', () => {
    const sessions = index(
      session({ sessionId: 'old', freshness: 'lastKnown' }),
      session({ sessionId: 'now' }),
      session({ sessionId: 'rev', state: { kind: 'readyToReview' } }),
    );
    const items = [
      notification({ sessionId: 'old', createdAt: NOW - 600 * MINUTE }),
      notification({
        sessionId: 'rev',
        kind: { kind: 'readyToReview' },
        priority: 'p2',
        createdAt: NOW - 2 * MINUTE,
      }),
      notification({ sessionId: 'now', createdAt: NOW - 5 * MINUTE }),
    ];
    expect(deskNotes(items, false, sessions).notes.map((n) => n.sessionId)).toEqual([
      'now',
      'rev',
      'old',
    ]);
  });

  it('keeps a P1 note while its session still needs attention, or is not known', () => {
    const waiting = session({ sessionId: 'w1' });
    const live = notification({ sessionId: 'w1' });
    const unknown = notification({ sessionId: 'nobody' });
    expect(deskNotes([live, unknown], false, index(waiting)).notes).toHaveLength(2);
    expect(isStillWaiting(unknown, undefined)).toBe(true);
  });
});

describe('notificationStatus', () => {
  it('maps notification kinds', () => {
    expect(notificationStatus({ kind: 'readyToReview' })).toBe('review');
    expect(notificationStatus({ kind: 'needsAttention', attention: 'other' })).toBe('attention');
  });
});

describe('counts', () => {
  const counts = [
    {
      provider: 'claude' as const,
      state: { kind: 'needsAttention' as const, attention: 'permission' as const },
      lifecycle: 'observed' as const,
      freshness: 'liveVerified' as const,
      count: 2,
    },
    {
      provider: 'codex' as const,
      state: { kind: 'needsAttention' as const, attention: 'question' as const },
      lifecycle: 'observed' as const,
      freshness: 'lastKnown' as const,
      count: 4,
    },
    {
      provider: 'codex' as const,
      state: { kind: 'readyToReview' as const },
      lifecycle: 'ended' as const,
      freshness: 'liveVerified' as const,
      count: 1,
    },
  ];

  it('sums sessions per provider', () => {
    expect(providerTotals(counts)).toEqual({ all: 7, claude: 2, codex: 5 });
  });

  it('counts live waiting sessions only for the badge', () => {
    expect(waitingTotal(counts)).toBe(2);
  });
});

describe('open sessions and history', () => {
  const live = session({ sessionId: 'live', state: { kind: 'unknown' } });
  const ended = session({ sessionId: 'ended', lifecycle: 'ended' });
  const endedLive = session({ sessionId: 'ended-live', lifecycle: 'ended' });
  const stale = session({ sessionId: 'stale', state: { kind: 'unknown' }, freshness: 'lastKnown' });

  it('counts only an observed, live-verified session as open', () => {
    expect(isCurrent(live)).toBe(true);
    expect(isCurrent(ended)).toBe(false);
    expect(isCurrent(stale)).toBe(false);
  });

  it('splits the other section between the open list and the history', () => {
    const waiting = session({ sessionId: 'waiting' });
    const view = dashboard({
      sections: { waiting: [waiting], other: [live, ended, stale] },
    });
    expect(currentSessions(view).map((s) => s.sessionId)).toEqual(['waiting', 'live']);
    expect(historySessions(view).map((s) => s.sessionId)).toEqual(['ended', 'stale']);
    expect(historySessions(dashboard({ sections: { other: [endedLive] } }))).toHaveLength(1);
  });

  it('orders by urgency, then by the newest sight', () => {
    const review = session({ sessionId: 'review', state: { kind: 'readyToReview' } });
    const busy = session({ sessionId: 'busy', state: { kind: 'activityObserved' } });
    const older = session({ sessionId: 'older', lastSeenAt: NOW - 60 * MINUTE });
    const newer = session({ sessionId: 'newer', lastSeenAt: NOW });
    expect([busy, live, review, older, newer].sort(byUrgency(NOW)).map((s) => s.sessionId)).toEqual(
      ['newer', 'older', 'review', 'busy', 'live'],
    );
  });
});

describe('projectGroups', () => {
  it('groups by folder and numbers namesakes by folder, whatever the order', () => {
    const a = session({ sessionId: 'a', projectName: 'app', projectKey: 'c:\\b\\app' });
    const b = session({ sessionId: 'b', projectName: 'app', projectKey: 'c:\\a\\app' });
    const c = session({ sessionId: 'c', projectName: 'app', projectKey: 'c:\\b\\app' });
    const other = session({ sessionId: 'd', projectName: 'api', projectKey: 'c:\\api' });
    const groups = projectGroups(tr, [a, b, c, other]);
    expect(groups.map((g) => [g.title, g.sessions.map((s) => s.sessionId)])).toEqual([
      ['app (2)', ['a', 'c']],
      ['app (1)', ['b']],
      ['api', ['d']],
    ]);
  });

  it('keeps sessions without a folder apart by name and marks unnamed ones', () => {
    const unnamed = session({ sessionId: 'x', projectName: null, projectKey: null });
    const groups = projectGroups(tr, [unnamed]);
    expect(groups).toHaveLength(1);
    expect(groups[0]!.unnamed).toBe(true);
    expect(groups[0]!.key).toBe('unknown:');
  });
});

describe('matchesSearch', () => {
  const named = session({ projectName: 'IŞIK', name: 'Ödeme akışı' });

  it('matches project, session name and provider, ignoring case in the language', () => {
    expect(matchesSearch(tr, named, 'Claude Code', 'ışık')).toBe(true);
    expect(matchesSearch(tr, named, 'Claude Code', 'ÖDEME')).toBe(true);
    expect(matchesSearch(tr, named, 'Claude Code', 'claude')).toBe(true);
    expect(matchesSearch(tr, named, 'Claude Code', 'codex')).toBe(false);
  });

  it('matches everything on a blank query and never the session id', () => {
    expect(matchesSearch(tr, named, 'Claude Code', '   ')).toBe(true);
    expect(matchesSearch(tr, named, 'Claude Code', 'a3f9c2d1')).toBe(false);
  });
});
