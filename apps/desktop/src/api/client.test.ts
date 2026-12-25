import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
const listen = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: (...args: unknown[]) => listen(...args) }));

const { i18nFor } = await import('../i18n');
const {
  api,
  CommandError,
  errorMessage,
  isLimitPopup,
  isPopupView,
  onDashboardChanged,
  onPopupOpen,
  onPopupUpdate,
  onLiveNotice,
  toAppError,
} = await import('./client');

beforeEach(() => {
  invoke.mockReset();
  listen.mockReset();
});

describe('api', () => {
  it('sends ids only, with camelCase arguments', async () => {
    invoke.mockResolvedValue(null);
    await api.openWorkspaceFolder({ provider: 'claude', sessionId: 's1' });
    expect(invoke).toHaveBeenCalledWith('open_workspace_folder', {
      session: { provider: 'claude', sessionId: 's1' },
    });
    await api.dismiss('18446744073709551615');
    expect(invoke).toHaveBeenLastCalledWith('dismiss', { receipt: '18446744073709551615' });
  });

  it('wraps a typed backend error', async () => {
    invoke.mockRejectedValue({ kind: 'folder', reason: 'networkLocation' });
    const error = await api
      .openWorkspaceFolder({ provider: 'codex', sessionId: 's' })
      .catch((thrown: unknown) => thrown);
    expect(error).toBeInstanceOf(CommandError);
    expect(toAppError(error)).toEqual({ kind: 'folder', reason: 'networkLocation' });
    expect(errorMessage(i18nFor('tr'), toAppError(error))).toBe(
      'Ağ konumları güvenlik nedeniyle açılmıyor.',
    );
  });

  it('has a message for every reason a session was not shown', async () => {
    const reasons = [
      'noBridge',
      'noWindow',
      'elsewhere',
      'ambiguous',
      'noAnswer',
      'notFound',
      'notRunning',
      'notFocused',
      'notOpened',
      'unsupported',
    ];
    for (const language of ['tr', 'en'] as const) {
      const messages = new Set<string>();
      for (const reason of reasons) {
        invoke.mockRejectedValue({ kind: 'session', reason });
        const error = await api
          .openSession({ provider: 'claude', sessionId: 's' })
          .catch((thrown: unknown) => thrown);
        messages.add(errorMessage(i18nFor(language), toAppError(error)));
      }
      expect(messages.size).toBe(reasons.length);
      expect([...messages].join()).not.toMatch(/error\.session/);
    }
  });

  it('has a message for every reason a check for updates failed', () => {
    const reasons = ['unreachable', 'tooManyRequests', 'unexpectedAnswer', 'unsupported'] as const;
    for (const language of ['tr', 'en'] as const) {
      const messages = reasons.map((reason) =>
        errorMessage(i18nFor(language), toAppError({ kind: 'update', reason })),
      );
      expect(new Set(messages).size).toBe(reasons.length);
      expect(messages.join()).not.toMatch(/error\.update/);
    }
  });

  it('has a message for every reason the Bridge was not added', async () => {
    const reasons = ['packageMissing', 'noEditor', 'refused', 'unfinished'] as const;
    for (const language of ['tr', 'en'] as const) {
      const messages = reasons.map((reason) =>
        errorMessage(i18nFor(language), { kind: 'bridge', reason }),
      );
      expect(new Set(messages).size).toBe(reasons.length);
      expect(messages.join()).not.toMatch(/error\.bridge/);
    }
  });

  it('maps anything unknown to internal', async () => {
    invoke.mockRejectedValue('IPC broke at C:\\secret\\path');
    const error = await api.dashboard().catch((thrown: unknown) => thrown);
    expect(toAppError(error)).toEqual({ kind: 'internal' });
    expect(errorMessage(i18nFor('tr'), toAppError(error))).not.toMatch(/secret/);
  });
});

describe('onDashboardChanged', () => {
  it('passes valid revisions and ignores anything else', async () => {
    let handler: ((event: { payload: unknown }) => void) | undefined;
    listen.mockImplementation((_name: string, callback: typeof handler) => {
      handler = callback;
      return Promise.resolve(() => {});
    });
    const seen: string[] = [];
    await onDashboardChanged((revision) => seen.push(revision));
    expect(listen).toHaveBeenCalledWith('dashboard://changed', expect.any(Function));
    for (const payload of ['42', 7, '-1', 'abc', '1'.repeat(21), null, { revision: 1 }, 1.5]) {
      handler?.({ payload });
    }
    expect(seen).toEqual(['42', '7']);
  });
});

const POPUP = {
  id: '9007199254740993',
  priority: 'p1',
  kind: 'question',
  provider: 'claude',
  project: 'klauvie',
  limit: null,
  more: 2,
};
const LIMIT = {
  kind: 'limitWarning',
  provider: 'codex',
  account: null,
  periodMinutes: 300,
  used: 9150,
  resetsAt: null,
};
const LIMIT_POPUP = {
  id: 'limit-5',
  priority: 'p2',
  kind: 'limitWarning',
  provider: 'codex',
  project: null,
  limit: LIMIT,
  more: 0,
};

describe('popup api', () => {
  it('sends the id only, with camelCase arguments', async () => {
    invoke.mockResolvedValue(null);
    await api.popupOpen('7');
    expect(invoke).toHaveBeenLastCalledWith('popup_open', { id: '7' });
    await api.popupGo('7');
    expect(invoke).toHaveBeenLastCalledWith('popup_go', { id: '7' });
    await api.popupClose('7');
    expect(invoke).toHaveBeenLastCalledWith('popup_close', { id: '7' });
    await api.popupHold('7', true);
    expect(invoke).toHaveBeenLastCalledWith('popup_hold', { id: '7', held: true });
    await api.popupSettled(true);
    expect(invoke).toHaveBeenLastCalledWith('popup_settled', { settled: true });
  });

  it('accepts only a complete, well-formed popup', () => {
    expect(isPopupView(POPUP)).toBe(true);
    expect(isPopupView({ ...POPUP, project: null })).toBe(true);
    for (const bad of [
      null,
      'x',
      {},
      { ...POPUP, id: '0' },
      { ...POPUP, id: 7 },
      { ...POPUP, id: '1'.repeat(20) },
      { ...POPUP, priority: 'p3' },
      { ...POPUP, kind: 'done' },
      { ...POPUP, provider: 'other' },
      { ...POPUP, project: 4 },
      { ...POPUP, more: -1 },
      { ...POPUP, more: 1.5 },
    ]) {
      expect(isPopupView(bad)).toBe(false);
    }
  });

  it('onPopupUpdate and onPopupOpen pass valid payloads and ignore anything else', async () => {
    const handlers = new Map<string, (event: { payload: unknown }) => void>();
    listen.mockImplementation((name: string, callback: (event: { payload: unknown }) => void) => {
      handlers.set(name, callback);
      return Promise.resolve(() => {});
    });
    const views: unknown[] = [];
    const opened: string[] = [];
    await onPopupUpdate((view) => views.push(view));
    await onPopupOpen((id) => opened.push(id));
    for (const payload of [POPUP, { ...POPUP, kind: 'done' }, null, 'x']) {
      handlers.get('popup://update')?.({ payload });
    }
    for (const payload of ['42', 'limit-5', 42, '-1', 'abc', '0', 'limit-0', 'limit-', null]) {
      handlers.get('popup://open')?.({ payload });
    }
    expect(views).toEqual([POPUP]);
    expect(opened).toEqual(['42', 'limit-5']);
  });
});

describe('first setup api', () => {
  it('reads and changes the progress and asks what is installed', async () => {
    invoke.mockResolvedValue(null);
    await api.onboarding();
    expect(invoke.mock.lastCall?.[0]).toBe('onboarding');
    await api.changeOnboarding({ kind: 'advance', from: 'welcome' });
    expect(invoke).toHaveBeenLastCalledWith('change_onboarding', {
      change: { kind: 'advance', from: 'welcome' },
    });
    await api.environment();
    expect(invoke.mock.lastCall?.[0]).toBe('environment');
  });
});

describe('usage api', () => {
  it('reads the limits and changes the notice setting', async () => {
    invoke.mockResolvedValue(null);
    await api.usageLimits();
    expect(invoke.mock.lastCall?.[0]).toBe('usage_limits');
    await api.setUsageNotices(false);
    expect(invoke).toHaveBeenLastCalledWith('set_usage_notices', { enabled: false });
  });

  it('accepts a limit popup only when its limit belongs to it', () => {
    expect(isLimitPopup('limit-5')).toBe(true);
    expect(isLimitPopup('5')).toBe(false);
    expect(isPopupView(LIMIT_POPUP)).toBe(true);
    for (const bad of [
      { ...LIMIT_POPUP, limit: null },
      { ...LIMIT_POPUP, id: '5' },
      { ...LIMIT_POPUP, limit: { ...LIMIT, used: 10_001 } },
      { ...LIMIT_POPUP, limit: { ...LIMIT, periodMinutes: 0 } },
      { ...LIMIT_POPUP, limit: { ...LIMIT, kind: 'limitReached' } },
      { ...LIMIT_POPUP, limit: { ...LIMIT, provider: 'claude' } },
      { ...POPUP, limit: LIMIT },
      { ...POPUP, id: 'limit-5' },
    ]) {
      expect(isPopupView(bad), JSON.stringify(bad)).toBe(false);
    }
  });

  it('onLiveNotice ignores anything that is not a notice', async () => {
    let handler: ((event: { payload: unknown }) => void) | undefined;
    listen.mockImplementation((_name: string, callback: typeof handler) => {
      handler = callback;
      return Promise.resolve(() => {});
    });
    const seen: unknown[] = [];
    await onLiveNotice((notice) => seen.push(notice));
    for (const payload of [LIMIT_POPUP, LIMIT, null, 'x', POPUP, { ...POPUP, id: 'x' }]) {
      handler?.({ payload });
    }
    expect(seen).toEqual([LIMIT_POPUP, POPUP]);
  });
});

describe('errorMessage', () => {
  it('has no exclamation marks and no raw error kinds', () => {
    const errors = [
      { kind: 'busy' },
      { kind: 'timeout' },
      { kind: 'shuttingDown' },
      { kind: 'alreadyRunning' },
      { kind: 'runtimeUnavailable' },
      { kind: 'invalidInput', field: 'receipt' },
      { kind: 'notFound' },
      { kind: 'rateLimited' },
      { kind: 'onboardingMoved' },
      { kind: 'storage' },
      { kind: 'internal' },
      { kind: 'trust', reason: 'healthNotVerified' },
    ] as const;
    for (const error of errors) {
      for (const locale of ['tr', 'en'] as const) {
        const message = errorMessage(i18nFor(locale), error);
        expect(message).not.toMatch(/!/);
        expect(message.length).toBeGreaterThan(5);
        expect(message).not.toMatch(/^error\./); // a missing key would show its name
      }
    }
  });
});
