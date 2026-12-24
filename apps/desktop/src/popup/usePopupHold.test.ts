import { act, renderHook } from '@testing-library/react';
import { beforeEach, expect, it, vi } from 'vitest';

const popupHold = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock('../api/client', () => ({ api: { popupHold } }));

import { usePopupHold } from './usePopupHold';

const sendFor = (id: string) => (action: (id: string) => Promise<unknown>) => void action(id);

beforeEach(() => popupHold.mockClear());

it('stays held until both the pointer and the voice let go', () => {
  const { result } = renderHook(usePopupHold, { initialProps: sendFor('1') });
  act(() => {
    result.current('voice', true);
    result.current('pointer', true);
    result.current('pointer', false);
    result.current('voice', false);
  });
  expect(popupHold.mock.calls).toEqual([
    ['1', true],
    ['1', true],
    ['1', true],
    ['1', false],
  ]);
});

it('starts a new popup without the holds of the one before', () => {
  const { result, rerender } = renderHook(usePopupHold, { initialProps: sendFor('1') });
  act(() => result.current('pointer', true));
  rerender(sendFor('2'));
  act(() => {
    result.current('voice', true);
    result.current('voice', false);
  });
  expect(popupHold).toHaveBeenLastCalledWith('2', false);
});
