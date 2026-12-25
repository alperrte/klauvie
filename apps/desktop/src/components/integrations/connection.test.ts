import { describe, expect, it } from 'vitest';

import type { TrustCandidateView, TrustRecordView, TrustView } from '../../api/types';
import { providerGroups } from './connection';

function candidate(overrides: Partial<TrustCandidateView> = {}): TrustCandidateView {
  return {
    provider: 'claude',
    configurationId: 'cfg-user',
    scope: 'user',
    directory: 'C:\\Users\\dev\\.claude',
    status: 'approvalNeeded',
    liveVerified: true,
    health: 'verified',
    providerReviewMayBeRequired: false,
    receiverAuthenticated: true,
    timeLimitOutdated: false,
    statusLine: null,
    limitsPlugin: null,
    capabilities: [{ capability: 'stop', vsCodePanel: true, cli: false }],
    trusted: false,
    ...overrides,
  };
}

function record(overrides: Partial<TrustRecordView> = {}): TrustRecordView {
  return {
    provider: 'claude',
    configurationId: 'cfg-user',
    scope: 'user',
    surface: 'vsCodePanel',
    directory: 'C:\\Users\\dev\\.claude',
    approvedAt: 0,
    contractVersion: 2,
    validity: 'valid',
    status: 'connected',
    selected: ['stop'],
    active: ['stop'],
    withdrawn: [],
    ...overrides,
  };
}

const view = (
  candidates: TrustCandidateView[],
  records: TrustRecordView[],
  unreadable: TrustView['unreadable'] = [],
): TrustView => ({
  contractVersion: 2,
  candidates,
  records,
  unreadable,
  loadFailed: false,
  claudeLimits: 'off',
});

describe('providerGroups', () => {
  it('always returns Claude Code and Codex, even with nothing found', () => {
    expect(providerGroups(view([], []))).toEqual([
      { provider: 'claude', state: 'notInstalled', main: null, others: [] },
      { provider: 'codex', state: 'notInstalled', main: null, others: [] },
    ]);
  });

  it('never calls a provider whose folder could not be read not installed', () => {
    const states = providerGroups(view([], [], ['codex'])).map((group) => group.state);
    expect(states).toEqual(['notInstalled', 'undetermined']);
  });

  it('lists each configuration once, joining a candidate with its record', () => {
    const groups = providerGroups(view([candidate({ status: 'connected' })], [record()]));
    expect(groups[0]!.main).toMatchObject({ configurationId: 'cfg-user', state: 'connected' });
    expect(groups[0]!.others).toEqual([]);
  });

  it('never merges two configurations of one provider', () => {
    const project = { configurationId: 'cfg-p', scope: 'project' as const, directory: 'D:\\p' };
    const groups = providerGroups(view([candidate(), candidate(project)], [record(project)]));
    expect(groups[0]!.main?.configurationId).toBe('cfg-p'); // approved leads
    expect(groups[0]!.others.map((entry) => entry.configurationId)).toEqual(['cfg-user']);
    expect(groups[0]!.others[0]!.state).toBe('approvalNeeded');
  });

  it('keeps an approval whose folder is gone, as its own entry', () => {
    const groups = providerGroups(
      view([], [record({ provider: 'codex', configurationId: 'cfg-x', status: 'problem' })]),
    );
    expect(groups[1]!.main).toMatchObject({ candidate: null, state: 'problem' });
  });
});
