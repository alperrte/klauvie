import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
let emit: ((event: { payload: unknown }) => void) | undefined;
const unlisten = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: (_name: string, callback: typeof emit) => {
    emit = callback;
    return Promise.resolve(unlisten);
  },
}));

const { usePopup } = await import('./usePopup');

const FIRST = {
  id: '1',
  limit: null,
  priority: 'p1',
  kind: 'question',
  provider: 'claude',
  project: 'klauvie',
  more: 0,
};
const SECOND = { ...FIRST, id: '2', kind: 'permission' };

beforeEach(() => {
  invoke.mockReset();
  unlisten.mockReset();
  emit = undefined;
});

describe('usePopup', () => {
  it('starts empty and shows what the backend answers', async () => {
    invoke.mockResolvedValue(FIRST);
    const { result } = renderHook(() => usePopup());
    expect(result.current).toBeNull();
    await waitFor(() => expect(result.current).toEqual(FIRST));
    expect(invoke).toHaveBeenCalledWith('popup_current', undefined);
  });

  it('follows pushed updates and ignores invalid ones', async () => {
    invoke.mockResolvedValue(null);
    const { result } = renderHook(() => usePopup());
    await waitFor(() => expect(emit).toBeDefined());
    act(() => emit?.({ payload: SECOND }));
    expect(result.current).toEqual(SECOND);
    act(() => emit?.({ payload: { ...FIRST, kind: 'done' } }));
    expect(result.current).toEqual(SECOND);
  });

  it('does not let an older answer replace a newer pushed update', async () => {
    let answer!: (value: unknown) => void;
    invoke.mockReturnValue(
      new Promise((resolve) => {
        answer = resolve;
      }),
    );
    const { result } = renderHook(() => usePopup());
    await waitFor(() => expect(invoke).toHaveBeenCalled());
    act(() => emit?.({ payload: SECOND }));
    await act(async () => answer(FIRST));
    expect(result.current).toEqual(SECOND);
  });

  it('stops listening on unmount', async () => {
    invoke.mockResolvedValue(null);
    const { unmount } = renderHook(() => usePopup());
    await waitFor(() => expect(invoke).toHaveBeenCalled());
    unmount();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });
});
