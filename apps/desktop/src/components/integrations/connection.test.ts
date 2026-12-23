import { describe, expect, it } from 'vitest';

import type { TrustCandidateView, TrustRecordView, TrustView } from '../../api/types';
import { connectionState, providerGroups } from './connection';

function candidate(overrides: Partial<TrustCandidateView> = {}): TrustCandidateView {
  return {
    provider: 'claude',
    configurationId: 'cfg-user',
    scope: 'user',
    directory: 'C:\\Users\\dev\\.claude',
    health: 'verified',
    providerReviewMayBeRequired: false,
    receiverAuthenticated: true,
    timeLimitOutdated: false,
    statusLine: null,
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
    selected: ['stop'],
    active: ['stop'],
    withdrawn: [],
    ...overrides,
  };
}

const view = (candidates: TrustCandidateView[], records: TrustRecordView[]): TrustView => ({
  contractVersion: 2,
  candidates,
  records,
  loadFailed: false,
  claudeLimits: false,
});

describe('connectionState', () => {
  it('needs both trust and a healthy check to read as connected', () => {
    expect(connectionState(candidate(), record())).toBe('connected');
    expect(
      connectionState(candidate({ health: 'configured', receiverAuthenticated: true }), record()),
    ).toBe('connected');
    expect(
      connectionState(candidate({ health: 'configured', receiverAuthenticated: false }), record()),
    ).toBe('problem');
    for (const health of ['disconnected', 'needsRepair', 'unknown'] as const)
      expect(connectionState(candidate({ health }), record())).toBe('problem');
    expect(connectionState(null, record())).toBe('problem');
  });

  it('shows a pending or running check of an approved configuration as checking', () => {
    expect(connectionState(candidate({ health: 'notChecked' }), record())).toBe('checking');
    expect(connectionState(candidate({ health: 'checking' }), record())).toBe('checking');
  });

  it('asks for re-approval when the approval no longer monitors anything', () => {
    expect(connectionState(candidate(), record({ validity: 'needsReapproval' }))).toBe(
      'reapproval',
    );
    expect(connectionState(candidate(), record({ validity: 'unreadable' }))).toBe('reapproval');
    expect(connectionState(candidate(), record({ active: [], withdrawn: ['stop'] }))).toBe(
      'reapproval',
    );
  });

  it('never reads a configuration without stored trust as connected', () => {
    expect(connectionState(candidate(), null)).toBe('approvalNeeded');
    expect(connectionState(candidate({ health: 'notChecked' }), null)).toBe('notConnected');
    expect(connectionState(candidate({ health: 'checking' }), null)).toBe('checking');
    expect(connectionState(candidate({ health: 'configured' }), null)).toBe('notConnected');
    expect(connectionState(null, null)).toBe('notConnected');
  });
});

describe('providerGroups', () => {
  it('always returns Claude Code and Codex, even with nothing found', () => {
    expect(providerGroups(view([], []))).toEqual([
      { provider: 'claude', main: null, others: [] },
      { provider: 'codex', main: null, others: [] },
    ]);
  });

  it('lists each configuration once, joining a candidate with its record', () => {
    const groups = providerGroups(view([candidate()], [record()]));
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
      view([], [record({ provider: 'codex', configurationId: 'cfg-x' })]),
    );
    expect(groups[1]!.main).toMatchObject({ candidate: null, state: 'problem' });
  });
});
