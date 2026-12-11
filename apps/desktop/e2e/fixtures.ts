// Test data for the E2E specs. Test environment only; production code never imports it.
import type { TrustView } from '../src/api/types';
import { dashboard, notification, session } from '../src/test/factories';
import { counts } from '../src/test/factories';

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
    loadFailed: false,
    candidates: [
      {
        provider: 'claude',
        configurationId: 'cfg-user',
        scope: 'user',
        directory: 'C:\\Users\\dev\\.claude',
        health: 'notChecked',
        providerReviewMayBeRequired: false,
        trusted: false,
        capabilities: [
          { capability: 'stop', vsCodePanel: true, cli: false },
          { capability: 'claudePermissionRequest', vsCodePanel: true, cli: false },
        ],
      },
    ],
  };
}
