// Test data for the E2E specs. Test environment only; production code never imports it.
import type { CenterItem, EnvironmentView, TrustView } from '../src/api/types';
import {
  counts,
  dashboard,
  notification,
  permission,
  question,
  questions,
  session,
} from '../src/test/factories';

export const waiting = session({
  sessionId: 's-wait',
  projectName: 'klauvie',
  workspace: 'C:\\secret\\klauvie',
});
export const review = session({
  provider: 'codex',
  sessionId: 's-review',
  projectName: 'notlar-api',
  workspace: 'C:\\secret\\notlar-api',
  state: { kind: 'readyToReview' },
});
export const stale = session({
  sessionId: 's-stale',
  projectName: 'eski-proje',
  freshness: 'lastKnown',
  state: { kind: 'unknown' },
});

export function populated() {
  return dashboard({
    sections: { waiting: [waiting], review: [review], lastKnown: [stale] },
    sessionCounts: counts([waiting, review, stale]),
    notifications: [
      notification({ sessionId: 's-wait', receipt: '11' }),
      notification({
        provider: 'codex',
        sessionId: 's-review',
        receipt: '12',
        priority: 'p2',
        kind: { kind: 'readyToReview' },
      }),
    ],
  });
}

export function trustView(): TrustView {
  return {
    contractVersion: 2,
    records: [],
    unreadable: [],
    loadFailed: false,
    claudeLimits: 'off',
    candidates: [
      {
        provider: 'claude',
        configurationId: 'cfg-user',
        scope: 'user',
        directory: 'C:\\Users\\dev\\.claude',
        status: 'undetermined',
        liveVerified: false,
        health: 'notChecked',
        providerReviewMayBeRequired: false,
        receiverAuthenticated: false,
        timeLimitOutdated: false,
        statusLine: 'notInstalled',
        limitsPlugin: 'notInstalled',
        trusted: false,
        capabilities: [
          { capability: 'stop', vsCodePanel: true, cli: false },
          { capability: 'claudePermissionRequest', vsCodePanel: true, cli: false },
        ],
      },
    ],
  };
}

/** Claude Code with VS Code, no Codex, and Klauvie Bridge still to be added. */
export function environmentView(): EnvironmentView {
  return {
    claudeCode: 'found',
    claudeCodeExtension: 'found',
    codex: 'notFound',
    codexExtension: 'notFound',
    vsCode: 'found',
    bridge: 'missing',
    bridgeTargets: [{ editor: 'stable', state: 'missing' }],
    configurations: [
      { provider: 'claude', configurationId: 'cfg-user', scope: 'user', hooks: 'installed' },
    ],
    unreadable: [],
  };
}

const LONG_WORD = 'configuration-without-any-break-'.repeat(4);

/**
 * Sessions whose notes carry the longest content the backend keeps: several questions with long
 * text and unbroken words, a permission summary at its limits (KL-010 layout checks) and
 * provider titles at theirs.
 */
export function richContent() {
  const asking = session({
    sessionId: 's-ask',
    projectName: 'klauvie',
    state: { kind: 'needsAttention', attention: 'question' },
    title: LONG_WORD.slice(0, 64),
  });
  const permitting = session({
    provider: 'claude',
    sessionId: 's-permit',
    projectName: 'notlar-api',
    title: 'Refactor the payment retries and the nightly invoice export job…',
  });
  const long = (n: number) => `${'Should the cache keep entries across restarts '.repeat(n)}?`;
  return dashboard({
    sections: { waiting: [asking, permitting] },
    sessionCounts: counts([asking, permitting]),
    notifications: [
      notification({
        sessionId: 's-ask',
        receipt: '21',
        kind: { kind: 'needsAttention', attention: 'question' },
        content: questions(
          [1, 2, 3, 4].map((n) =>
            question({
              header: `${LONG_WORD}`.slice(0, 48),
              text: `${LONG_WORD} ${long(n * 2)}`.slice(0, 400),
              options: [1, 2, 3, 4].map((o) => ({
                label: `${LONG_WORD} option ${o}`.slice(0, 120),
                description: `${long(4)} ${LONG_WORD}`.slice(0, 240),
              })),
              multiSelect: n % 2 === 0,
            }),
          ),
          true,
        ),
      }),
      notification({
        sessionId: 's-permit',
        receipt: '22',
        content: permission({
          program: 'x'.repeat(32),
          target: `${LONG_WORD}${LONG_WORD}`.slice(0, 160),
          detail: `${long(5)} ${LONG_WORD}`.slice(0, 200),
          truncated: true,
        }),
      }),
    ],
  });
}

const DAY = 24 * 60 * 60_000;

function startOfToday(): number {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** A moment shortly ago that is still today, even a minute after midnight. */
function recent(agoMs: number): number {
  return Math.max(Date.now() - agoMs, startOfToday());
}

/**
 * The stored history behind the Notifications screen: today, yesterday and an older day, two
 * providers, three projects, all kinds and all three states (KL-011). Receipts 11 and 12 are the
 * two desk notes of {@link populated}, so a change here reaches the dashboard.
 */
export function centerHistory(): CenterItem[] {
  const today = startOfToday();
  const asked = { kind: 'needsAttention', attention: 'question' } as const;
  const allow = { kind: 'needsAttention', attention: 'permission' } as const;
  return [
    {
      projectName: 'klauvie',
      notification: notification({
        sessionId: 's-wait',
        receipt: '11',
        kind: asked,
        createdAt: recent(60_000),
        content: questions(),
      }),
    },
    {
      projectName: 'notlar-api',
      notification: notification({
        provider: 'codex',
        sessionId: 's-review',
        receipt: '12',
        priority: 'p2',
        kind: { kind: 'readyToReview' },
        createdAt: recent(2 * 60_000),
      }),
    },
    {
      projectName: 'klauvie',
      notification: notification({
        sessionId: 's-wait',
        receipt: '13',
        kind: allow,
        createdAt: recent(3 * 60_000),
        content: permission(),
      }),
    },
    {
      projectName: 'klauvie',
      notification: notification({
        sessionId: 's-wait',
        receipt: '8',
        kind: allow,
        createdAt: today - 6 * 60 * 60_000,
        readAt: today - 5 * 60 * 60_000,
      }),
    },
    {
      projectName: 'eski-proje',
      notification: notification({
        sessionId: 's-stale',
        receipt: '7',
        priority: 'p2',
        kind: { kind: 'readyToReview' },
        createdAt: today - 8 * 60 * 60_000,
        dismissedAt: today - 7 * 60 * 60_000,
      }),
    },
    {
      projectName: 'notlar-api',
      notification: notification({
        provider: 'codex',
        sessionId: 's-review',
        receipt: '3',
        kind: asked,
        createdAt: today - 5 * DAY,
        readAt: today - 5 * DAY + 60_000,
      }),
    },
  ];
}

/** A history longer than one window, to check that it is read in controlled steps. */
export function longHistory(total: number): CenterItem[] {
  const now = Date.now();
  return Array.from({ length: total }, (_, index) => ({
    projectName: 'klauvie',
    notification: notification({
      sessionId: 's-wait',
      receipt: String(1000 + index),
      createdAt: recent((index + 1) * 1000),
      readAt: index % 2 === 0 ? now : null,
    }),
  }));
}
