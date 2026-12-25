import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { AppInfo, InstallProblem, InstallView, UpdateView } from '../../api/types';
import { setLanguagePreference } from '../../i18n';
import { readAutomatic, readLastCheck, storeLastCheck } from '../../lib/lastCheck';
import { expectNoAxeViolations } from '../../test/axe';
import { ToastProvider } from '../ui';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
let progress: (event: { payload: unknown }) => void = () => undefined;
vi.mock('@tauri-apps/api/event', () => ({
  listen: (_name: string, handler: typeof progress) => {
    progress = handler;
    return Promise.resolve(() => undefined);
  },
}));

const { UpdateCheck } = await import('./UpdateCheck');
const { useUpdates } = await import('../../api/useUpdates');

const HOUR = 3_600_000;
const NEWER: UpdateView = {
  kind: 'newer',
  version: '0.2.0',
  prerelease: false,
  notes: '<b>Faster</b> start',
};
const check = () => userEvent.click(screen.getByRole('button', { name: 'Check for updates' }));
const press = (name: string) => userEvent.click(screen.getByRole('button', { name }));
const report = (view: InstallView) => act(() => progress({ payload: view }));
// The toasts have a status region of their own.
const status = () => screen.getAllByRole('status')[0];
const calls = (command: string) => invoke.mock.calls.filter(([name]) => name === command);

function backend(checked: () => Promise<UpdateView>) {
  invoke.mockImplementation((command: string) => {
    if (command === 'check_for_updates') return checked();
    if (command === 'update_install') return Promise.resolve({ kind: 'idle' });
    return Promise.resolve(null);
  });
}

function Screen({ support }: { support: AppInfo['updates'] }) {
  const info: AppInfo = { version: '0.1.0', channel: 'stable', updates: support, license: 'MIT' };
  return <UpdateCheck updates={useUpdates()} info={info} />;
}
const open = async (support: AppInfo['updates'] = 'available') => {
  const result = render(<Screen support={support} />, { wrapper: ToastProvider });
  await act(() => Promise.resolve());
  return result;
};

beforeEach(() => {
  invoke.mockReset();
  window.localStorage.clear();
  setLanguagePreference('en');
  backend(() => Promise.resolve(NEWER));
});

describe('UpdateCheck', () => {
  it('starts without an answer', async () => {
    await open();
    expect(screen.getByText('Not checked yet.')).toBeInTheDocument();
    expect(status()).toBeEmptyDOMElement();
    expect(calls('check_for_updates')).toHaveLength(0);
  });

  it.each<[UpdateView, string]>([
    [{ kind: 'noReleases' }, 'No version of Klauvie has been published yet.'],
    [{ kind: 'nothingNewer' }, 'No newer version has been published.'],
    [NEWER, 'Klauvie 0.2.0 has been published.'],
    [
      { ...NEWER, version: '0.2.0-beta.1', prerelease: true },
      'Klauvie 0.2.0-beta.1 has been published as a trial version.',
    ],
  ])('says exactly what was found out: %j', async (view, text) => {
    backend(() => Promise.resolve(view));
    await open();
    await check();
    await waitFor(() => expect(status()).toHaveTextContent(text));
    expect(calls('check_for_updates')).toHaveLength(1);
    expect(screen.getByText(/^Last checked: /)).toBeInTheDocument();
    expect(readLastCheck()).not.toBeNull();
  });

  it.each([
    [true, "GitHub couldn't be reached."],
    [false, "This computer isn't connected to the internet."],
  ])('says why a check failed (online: %s) and keeps the last good time', async (onLine, text) => {
    const online = vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(onLine);
    const before = Date.now() - HOUR;
    storeLastCheck(before);
    backend(() => Promise.reject({ kind: 'update', reason: 'unreachable' }));
    await open();
    await check();
    await waitFor(() => expect(status()).toHaveTextContent(text));
    expect(readLastCheck()).toBe(before);
    online.mockRestore();
  });

  it('runs one check at a time', async () => {
    let answer: (view: UpdateView) => void = () => undefined;
    backend(() => new Promise<UpdateView>((resolve) => (answer = resolve)));
    await open();
    await check();
    const busy = screen.getByRole('button', { name: 'Checking…' });
    expect(busy).toHaveAttribute('aria-disabled', 'true');
    await userEvent.click(busy);
    expect(calls('check_for_updates')).toHaveLength(1);
    answer({ kind: 'nothingNewer' });
    expect(await screen.findByRole('button', { name: 'Check for updates' })).toHaveFocus();
  });

  it('goes from the offer to the installation, one agreement at a time', async () => {
    const { container } = await open();
    await check();
    const offer = await screen.findByRole('group', { name: 'Update to Klauvie 0.2.0' });
    expect(offer).toHaveTextContent('This version0.1.0New version0.2.0');
    // Release notes are text: their markup is shown, never drawn.
    expect(screen.getByText('<b>Faster</b> start')).toBeInTheDocument();

    await press('Update now');
    expect(calls('download_update')).toHaveLength(1);
    expect(offer).toHaveFocus();
    report({ kind: 'downloading', version: '0.2.0', received: 2_500_000, total: null });
    expect(screen.getByRole('progressbar')).not.toHaveAttribute('value');
    report({ kind: 'downloading', version: '0.2.0', received: 2_500_000, total: 10_000_000 });
    expect(screen.getByRole('progressbar')).toHaveAttribute('value', '2500000');
    expect(screen.getByText('2.5 MB of 10.0 MB')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Check for updates' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );

    report({ kind: 'ready', version: '0.2.0' });
    expect(status()).toHaveTextContent('its signature is verified');
    await expectNoAxeViolations(container);
    expect(calls('install_update')).toHaveLength(0);
    await press('Restart and install');
    expect(calls('install_update')).toHaveLength(1);
    report({ kind: 'installing', version: '0.2.0' });
    expect(status()).toHaveTextContent('Klauvie is closing');
    expect(screen.queryByRole('button', { name: 'Restart and install' })).not.toBeInTheDocument();
  });

  it('cancels a download and offers it again', async () => {
    await open();
    await check();
    await screen.findByRole('button', { name: 'Update now' });
    report({ kind: 'downloading', version: '0.2.0', received: 1, total: 2 });
    await press('Cancel');
    expect(calls('cancel_update')).toHaveLength(1);
    report({ kind: 'idle' });
    expect(screen.getByRole('button', { name: 'Update now' })).toBeInTheDocument();
  });

  it('puts the update away for later', async () => {
    await open();
    await check();
    await screen.findByRole('button', { name: 'Later' });
    await press('Later');
    expect(screen.queryByRole('group')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Check for updates' })).toHaveFocus();
  });

  it.each<[InstallProblem, string]>([
    ['notVerified', "isn't signed by Klauvie"],
    ['unreachable', 'the connection was lost'],
    ['notStarted', "The installer couldn't be started"],
  ])('says why nothing was installed: %s', async (reason, text) => {
    await open();
    report({ kind: 'failed', version: '0.2.0', reason });
    expect(status()).toHaveTextContent(text);
    await press('Try again');
    expect(calls('download_update')).toHaveLength(1);
  });

  it.each<[AppInfo['updates'], string]>([
    ['noKey', "Installing updates isn't set up in this copy."],
    ['development', 'This copy was built from the source code'],
  ])('only points to the releases when it cannot install: %s', async (support, text) => {
    await open(support);
    await check();
    expect(await screen.findByText(text, { exact: false })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Update now' })).not.toBeInTheDocument();
    await press('Open the releases page');
    expect(invoke).toHaveBeenCalledWith('open_project_page', { page: 'releaseNotes' });
  });

  it('remembers that the user turned the automatic check off', async () => {
    await open();
    const automatic = screen.getByRole('switch', { name: /Check automatically/ });
    expect(automatic).toBeChecked();
    await userEvent.click(automatic);
    expect(automatic).not.toBeChecked();
    expect(readAutomatic()).toBe(false);
  });
});
