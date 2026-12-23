import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
const listen = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: (...args: unknown[]) => listen(...args) }));

const { useUsage, useUsageNotice } = await import('./useUsage');

const usage = (revision: string) => ({ revision, notices: true, providers: [] });

beforeEach(() => {
  invoke.mockReset();
  listen.mockReset();
});

describe('useUsage', () => {
  it('reads only with a revision, again when it changes, and keeps the last good values', async () => {
    invoke.mockResolvedValueOnce(usage('1')).mockRejectedValueOnce({ kind: 'internal' });
    const { result, rerender } = renderHook(
      ({ revision }: { revision: string | null }) => useUsage(revision),
      { initialProps: { revision: null as string | null } },
    );
    expect(invoke).not.toHaveBeenCalled();
    rerender({ revision: '1' });
    await waitFor(() => expect(result.current).toEqual(usage('1')));
    rerender({ revision: '1' });
    expect(invoke).toHaveBeenCalledTimes(1);
    rerender({ revision: '2' });
    await act(async () => {});
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(result.current).toEqual(usage('1'));
  });
});

describe('useUsageNotice', () => {
  it('passes notices to the latest handler and stops listening on unmount', async () => {
    let send: ((event: { payload: unknown }) => void) | undefined;
    const stop = vi.fn();
    listen.mockImplementation((_name: string, callback: typeof send) => {
      send = callback;
      return Promise.resolve(stop);
    });
    const first = vi.fn();
    const second = vi.fn();
    const { rerender, unmount } = renderHook(({ on }) => useUsageNotice(on), {
      initialProps: { on: first },
    });
    await act(async () => {});
    rerender({ on: second });
    const notice = {
      kind: 'limitRenewed',
      provider: 'claude',
      account: null,
      periodMinutes: 300,
      used: 0,
      resetsAt: null,
    };
    send?.({ payload: notice });
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledWith(notice);
    unmount();
    expect(stop).toHaveBeenCalledTimes(1);
  });
});
