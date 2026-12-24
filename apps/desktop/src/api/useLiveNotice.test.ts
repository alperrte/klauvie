import { act, renderHook } from '@testing-library/react';
import { expect, it, vi } from 'vitest';

const listen = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/event', () => ({ listen }));

import { useLiveNotice } from './useLiveNotice';

it('passes notices to the latest handler and stops listening on unmount', async () => {
  let send: ((event: { payload: unknown }) => void) | undefined;
  const stop = vi.fn();
  listen.mockImplementation((_name: string, callback: typeof send) => {
    send = callback;
    return Promise.resolve(stop);
  });
  const first = vi.fn();
  const second = vi.fn();
  const { rerender, unmount } = renderHook(({ on }) => useLiveNotice(on), {
    initialProps: { on: first },
  });
  await act(async () => {});
  rerender({ on: second });
  const notice = {
    id: '7',
    priority: 'p1',
    kind: 'question',
    provider: 'claude',
    project: null,
    limit: null,
    more: 0,
  };
  send?.({ payload: notice });
  expect(first).not.toHaveBeenCalled();
  expect(second).toHaveBeenCalledWith(notice);
  unmount();
  expect(stop).toHaveBeenCalledTimes(1);
});
