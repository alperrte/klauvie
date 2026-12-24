import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { UpdateView } from '../../api/types';
import { setLanguagePreference } from '../../i18n';
import { readLastCheck, storeLastCheck } from '../../lib/lastCheck';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const { UpdateCheck } = await import('./UpdateCheck');

const HOUR = 3_600_000;
const check = () => userEvent.click(screen.getByRole('button', { name: 'Check for updates' }));

beforeEach(() => {
  invoke.mockReset();
  window.localStorage.clear();
  setLanguagePreference('en');
});

describe('UpdateCheck', () => {
  it('asks nothing until the button is pressed', () => {
    render(<UpdateCheck />);
    expect(screen.getByText('Not checked yet.')).toBeInTheDocument();
    expect(screen.getByRole('status')).toBeEmptyDOMElement();
    expect(invoke).not.toHaveBeenCalled();
  });

  it.each<[UpdateView, string]>([
    [{ kind: 'noReleases' }, 'No version of Klauvie has been published yet.'],
    [{ kind: 'nothingNewer' }, 'No newer version has been published.'],
    [{ kind: 'newer', version: '0.2.0', prerelease: false }, 'Klauvie 0.2.0 has been published.'],
    [
      { kind: 'newer', version: '0.2.0-beta.1', prerelease: true },
      'Klauvie 0.2.0-beta.1 has been published as a trial version.',
    ],
  ])('says exactly what was found out: %j', async (view, text) => {
    invoke.mockResolvedValue(view);
    render(<UpdateCheck />);
    await check();
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent(text));
    expect(invoke).toHaveBeenCalledExactlyOnceWith('check_for_updates', undefined);
    expect(screen.getByText(/^Last checked: /)).toBeInTheDocument();
    expect(readLastCheck()).not.toBeNull();
  });

  it('says why a check failed and keeps the time of the last good one', async () => {
    const before = Date.now() - HOUR;
    storeLastCheck(before);
    invoke.mockRejectedValue({ kind: 'update', reason: 'unreachable' });
    render(<UpdateCheck />);
    await check();
    await waitFor(() =>
      expect(screen.getByRole('status')).toHaveTextContent("GitHub couldn't be reached."),
    );
    expect(readLastCheck()).toBe(before);
  });

  it('runs one check at a time', async () => {
    let answer: (view: UpdateView) => void = () => undefined;
    invoke.mockReturnValue(new Promise<UpdateView>((resolve) => (answer = resolve)));
    render(<UpdateCheck />);
    await check();
    const busy = screen.getByRole('button', { name: 'Checking…' });
    expect(busy).toHaveAttribute('aria-disabled', 'true');
    await userEvent.click(busy);
    expect(invoke).toHaveBeenCalledTimes(1);
    answer({ kind: 'nothingNewer' });
    expect(await screen.findByRole('button', { name: 'Check for updates' })).toHaveFocus();
  });
});
