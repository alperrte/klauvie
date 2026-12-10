import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { dashboard } from '../test/factories';

const invoke = vi.fn();
let emit: ((event: { payload: unknown }) => void) | undefined;
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: (_name: string, callback: typeof emit) => {
    emit = callback;
    return Promise.resolve(() => {
      emit = undefined;
    });
  },
}));

const { useDashboard } = await import('./useDashboard');

interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
}

function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

beforeEach(() => {
  invoke.mockReset();
  emit = undefined;
});

describe('useDashboard', () => {
  it('subscribes, loads and refetches on a newer revision only', async () => {
    invoke.mockResolvedValueOnce(dashboard({ revision: '5' }));
    const { result } = renderHook(() => useDashboard());
    await waitFor(() => expect(result.current.view?.revision).toBe('5'));
    expect(emit).toBeDefined();

    act(() => emit?.({ payload: '5' }));
    expect(invoke).toHaveBeenCalledTimes(1);

    invoke.mockResolvedValueOnce(dashboard({ revision: '6' }));
    act(() => emit?.({ payload: '6' }));
    await waitFor(() => expect(result.current.view?.revision).toBe('6'));
  });

  it('drops a response that was requested before the one on screen', async () => {
    invoke.mockResolvedValueOnce(dashboard({ revision: '1' }));
    const { result } = renderHook(() => useDashboard());
    await waitFor(() => expect(result.current.view).not.toBeNull());

    const slow = deferred<unknown>();
    const fast = deferred<unknown>();
    invoke.mockReturnValueOnce(slow.promise).mockReturnValueOnce(fast.promise);
    let first!: Promise<void>;
    let second!: Promise<void>;
    act(() => {
      first = result.current.refresh();
      second = result.current.selectProvider('codex');
    });
    await act(async () => {
      fast.resolve(dashboard({ revision: '3', provider: 'codex' }));
      await second;
      slow.resolve(dashboard({ revision: '2', provider: 'all' }));
      await first;
    });
    expect(result.current.view?.provider).toBe('codex');
    expect(result.current.view?.revision).toBe('3');
  });

  it('keeps the last view and reports a typed error when a refresh fails', async () => {
    invoke.mockResolvedValueOnce(dashboard({ revision: '1' }));
    const { result } = renderHook(() => useDashboard());
    await waitFor(() => expect(result.current.view).not.toBeNull());
    invoke.mockRejectedValueOnce({ kind: 'busy' });
    await act(() => result.current.refresh());
    expect(result.current.error).toEqual({ kind: 'busy' });
    expect(result.current.view?.revision).toBe('1');
  });
});
