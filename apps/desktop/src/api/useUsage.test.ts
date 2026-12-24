import { act, renderHook, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const { useUsage } = await import('./useUsage');

const usage = (revision: string) => ({ revision, notices: true, providers: [] });

beforeEach(() => {
  invoke.mockReset();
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
