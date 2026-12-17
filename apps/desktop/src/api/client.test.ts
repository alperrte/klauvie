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
  isPopupView,
  onDashboardChanged,
  onPopupOpen,
  onPopupUpdate,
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
    await api.markRead('18446744073709551615');
    expect(invoke).toHaveBeenLastCalledWith('mark_read', { receipt: '18446744073709551615' });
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
  receipt: '9007199254740993',
  priority: 'p1',
  kind: 'question',
  provider: 'claude',
  project: 'klauvie',
  more: 2,
};

describe('popup api', () => {
  it('sends the receipt only, with camelCase arguments', async () => {
    invoke.mockResolvedValue(null);
    await api.popupOpen('7');
    expect(invoke).toHaveBeenLastCalledWith('popup_open', { receipt: '7' });
    await api.popupClose('7');
    expect(invoke).toHaveBeenLastCalledWith('popup_close', { receipt: '7' });
    await api.popupHold('7', true);
    expect(invoke).toHaveBeenLastCalledWith('popup_hold', { receipt: '7', held: true });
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
      { ...POPUP, receipt: '0' },
      { ...POPUP, receipt: 7 },
      { ...POPUP, receipt: '1'.repeat(20) },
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
    await onPopupOpen((receipt) => opened.push(receipt));
    for (const payload of [POPUP, { ...POPUP, kind: 'done' }, null, 'x']) {
      handlers.get('popup://update')?.({ payload });
    }
    for (const payload of ['42', 42, '-1', 'abc', '0', null]) {
      handlers.get('popup://open')?.({ payload });
    }
    expect(views).toEqual([POPUP]);
    expect(opened).toEqual(['42']);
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
