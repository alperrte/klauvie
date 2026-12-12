import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
const listen = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: (...args: unknown[]) => listen(...args) }));

const { i18nFor } = await import('../i18n');
const { api, CommandError, errorMessage, onDashboardChanged, toAppError } =
  await import('./client');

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
