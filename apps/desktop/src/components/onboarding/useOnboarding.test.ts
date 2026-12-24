import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { OnboardingChange, OnboardingView } from '../../api/types';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const { useOnboarding } = await import('./useOnboarding');

const view = (patch: Partial<OnboardingView> = {}): OnboardingView => ({
  status: 'inProgress',
  step: 'welcome',
  skipped: [],
  newerAvailable: false,
  ...patch,
});

type Answer = OnboardingView | { kind: string };
const settle = (answer: Answer) =>
  'kind' in answer ? Promise.reject(answer) : Promise.resolve(answer);

/** Answers reads and changes from two queues; the last answer of each repeats. */
function backend(reads: Answer[], changes: Answer[] = []) {
  const take = (queue: Answer[]) => settle(queue.length > 1 ? queue.shift()! : queue[0]!);
  invoke.mockImplementation((command: string) => take(command === 'onboarding' ? reads : changes));
}

function sent(): OnboardingChange[] {
  return invoke.mock.calls
    .filter(([command]) => command === 'change_onboarding')
    .map(([, args]) => (args as { change: OnboardingChange }).change);
}

async function opened() {
  const hook = renderHook(() => useOnboarding());
  expect(hook.result.current.status).toBe('loading');
  await waitFor(() => expect(hook.result.current.status).not.toBe('loading'));
  return hook;
}

beforeEach(() => {
  invoke.mockReset();
  vi.spyOn(console, 'error').mockImplementation(() => {});
});

describe('useOnboarding', () => {
  it('opens a new setup and starts it with the first move', async () => {
    backend([view({ status: 'notStarted' })], [view(), view({ step: 'preferences' })]);
    const { result } = await opened();
    expect(result.current).toMatchObject({ status: 'open', step: 'welcome', back: null });
    await act(async () => result.current.next());
    expect(sent()).toEqual([{ kind: 'start' }, { kind: 'advance', from: 'welcome' }]);
    expect(result.current.step).toBe('preferences');
  });

  it('continues an interrupted setup on the step where it stopped', async () => {
    backend([view({ status: 'interrupted', step: 'preferences' })]);
    const { result } = await opened();
    expect(result.current).toMatchObject({ status: 'open', step: 'preferences' });
    expect(sent()).toEqual([]);
  });

  it('goes back on screen only, and forward again without moving the stored progress', async () => {
    backend([view({ step: 'preferences' })]);
    const { result } = await opened();
    act(() => result.current.back?.());
    expect(result.current.step).toBe('welcome');
    act(() => result.current.next());
    expect(result.current.step).toBe('preferences');
    expect(sent()).toEqual([]);
  });

  it('sends one change for a double click', async () => {
    backend([view()], [view({ step: 'preferences' })]);
    const { result } = await opened();
    await act(async () => {
      result.current.next();
      result.current.next();
    });
    expect(sent()).toEqual([{ kind: 'advance', from: 'welcome' }]);
  });

  it('marks a skipped step', async () => {
    backend(
      [view({ step: 'preferences' })],
      [view({ step: 'providers', skipped: ['preferences'] })],
    );
    const { result } = await opened();
    await act(async () => result.current.skipStep());
    expect(sent()).toEqual([{ kind: 'skipStep', from: 'preferences' }]);
    expect(result.current).toMatchObject({ step: 'providers', skipped: ['preferences'] });
  });

  it('shows the current step when the setup has moved on elsewhere', async () => {
    backend([view(), view({ step: 'preferences' })], [{ kind: 'onboardingMoved' }]);
    const { result } = await opened();
    await act(async () => result.current.next());
    expect(result.current).toMatchObject({ step: 'preferences', failed: false });
  });

  it('stays on the step when a change is not saved, and tries again', async () => {
    backend([view()], [{ kind: 'storage' }, view({ step: 'preferences' })]);
    const { result } = await opened();
    await act(async () => result.current.next());
    expect(result.current).toMatchObject({ status: 'open', step: 'welcome', failed: true });
    await act(async () => result.current.next());
    expect(result.current).toMatchObject({ step: 'preferences', failed: false });
  });

  it('closes when the whole setup is skipped', async () => {
    backend([view({ status: 'notStarted' })], [view({ status: 'skipped' })]);
    const { result } = await opened();
    await act(async () => result.current.skipAll());
    expect(sent()).toEqual([{ kind: 'skipAll' }]);
    expect(result.current.status).toBe('closed');
  });

  it('completes from the last step, also in a setup that was interrupted there', async () => {
    const last = { step: 'celebration' } as const;
    backend(
      [view({ ...last, status: 'interrupted' })],
      [view(last), view({ ...last, status: 'completed' })],
    );
    const { result } = await opened();
    await act(async () => result.current.complete());
    expect(sent()).toEqual([{ kind: 'start' }, { kind: 'complete' }]);
    expect(result.current.status).toBe('closed');
  });

  it('lets the user out even when skipping the setup cannot be saved', async () => {
    backend([view()], [{ kind: 'storage' }]);
    const { result } = await opened();
    await act(async () => result.current.skipAll());
    expect(result.current.status).toBe('closed');
  });

  it.each(['busy', 'timeout'])('reads once more when the first answer is %s', async (kind) => {
    backend([{ kind }, view({ step: 'providers' })]);
    const { result } = await opened();
    expect(result.current).toMatchObject({ status: 'open', step: 'providers' });
  });

  it.each(['completed', 'skipped', 'notRequired'] as const)(
    'never opens when %s',
    async (status) => {
      backend([view({ status })]);
      const { result } = await opened();
      expect(result.current.status).toBe('closed');
    },
  );

  it('closes when the progress cannot be read, and leaves a record without private data', async () => {
    invoke.mockRejectedValue({ kind: 'storage', path: 'C:\\Users\\someone\\klauvie.db' });
    const { result } = await opened();
    expect(result.current.status).toBe('closed');
    expect(vi.mocked(console.error).mock.calls).toEqual([
      ['Klauvie could not read the first setup: storage'],
    ]);
  });
});
