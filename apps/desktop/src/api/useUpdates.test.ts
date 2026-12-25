import { act, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { storeAutomatic, storeLastAttempt } from '../lib/lastCheck';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => undefined) }));

const { useUpdates } = await import('./useUpdates');

const SECOND = 1_000;
const HOUR = 3_600_000;
const checks = () => invoke.mock.calls.filter(([command]) => command === 'check_for_updates');
const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

let failing: boolean;
let onLine: boolean;

beforeEach(() => {
  vi.useFakeTimers();
  window.localStorage.clear();
  failing = false;
  onLine = true;
  vi.spyOn(navigator, 'onLine', 'get').mockImplementation(() => onLine);
  invoke.mockReset();
  invoke.mockImplementation((command: string) => {
    if (command !== 'check_for_updates') return Promise.resolve({ kind: 'idle' });
    return failing
      ? Promise.reject({ kind: 'update', reason: 'unreachable' })
      : Promise.resolve({ kind: 'newer', version: '0.2.0', prerelease: false, notes: null });
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('the automatic check', () => {
  it('waits for the start to be over and then asks once a day', async () => {
    const { result } = renderHook(useUpdates);
    await pass(9 * SECOND);
    expect(checks()).toHaveLength(0);
    await pass(SECOND);
    expect(checks()).toHaveLength(1);
    expect(result.current.announced).toBe('0.2.0');
    await pass(23 * HOUR);
    expect(checks()).toHaveLength(1);
    await pass(HOUR);
    expect(checks()).toHaveLength(2);
  });

  it('counts the check of an earlier run', async () => {
    storeLastAttempt(Date.now() - 20 * HOUR);
    renderHook(useUpdates);
    await pass(3 * HOUR);
    expect(checks()).toHaveLength(0);
    await pass(HOUR);
    expect(checks()).toHaveLength(1);
  });

  it('keeps a failure to itself and does not repeat it all day', async () => {
    failing = true;
    const { result } = renderHook(useUpdates);
    await pass(12 * HOUR);
    expect(checks()).toHaveLength(1);
    expect(result.current.answer).toBeNull();
    expect(result.current.checkedAt).toBeNull();
  });

  it('asks nothing without a network, and soon after it is back', async () => {
    onLine = false;
    renderHook(useUpdates);
    await pass(HOUR);
    expect(checks()).toHaveLength(0);
    onLine = true;
    window.dispatchEvent(new Event('online'));
    await pass(10 * SECOND);
    expect(checks()).toHaveLength(1);
  });

  it('stops when it is turned off, now and in the next run', async () => {
    const first = renderHook(useUpdates);
    act(() => first.result.current.setAutomatic(false));
    await pass(48 * HOUR);
    first.unmount();
    renderHook(useUpdates);
    await pass(48 * HOUR);
    expect(checks()).toHaveLength(0);
  });

  it('leaves no timer behind', () => {
    const { unmount } = renderHook(useUpdates);
    unmount();
    expect(vi.getTimerCount()).toBe(0);
  });
});

describe('the notice of a new version', () => {
  it('stays away once the user has seen it', async () => {
    const { result } = renderHook(useUpdates);
    await pass(10 * SECOND);
    act(() => result.current.acknowledge());
    expect(result.current.announced).toBeNull();
    await pass(24 * HOUR);
    expect(checks()).toHaveLength(2);
    expect(result.current.announced).toBeNull();
  });

  it('is not needed for an answer the user asked for', async () => {
    storeAutomatic(false);
    const { result } = renderHook(useUpdates);
    await act(() => result.current.check());
    expect(result.current.answer).not.toBeNull();
    expect(result.current.announced).toBeNull();
  });
});
