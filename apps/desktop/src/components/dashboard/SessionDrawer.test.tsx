import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ComponentProps } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { SessionNotificationsView, SessionRef } from '../../api/types';
import { expectNoAxeViolations } from '../../test/axe';
import { MINUTE, NOW, notification, session } from '../../test/factories';
import { DrawerLayout, ToastProvider } from '../ui';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const { SessionDrawer } = await import('./SessionDrawer');

const target: SessionRef = { provider: 'claude', sessionId: 's-1' };
const current = session({
  sessionId: 's-1',
  configurationId: 'cfg-1',
  workspace: 'C:\\work\\klauvie',
});

function panel(overrides: Partial<SessionNotificationsView> = {}): SessionNotificationsView {
  return {
    revision: '1',
    provider: 'claude',
    sessionId: 's-1',
    session: current,
    active: [],
    activeTotal: 0,
    moreActive: false,
    dismissed: [],
    dismissedTotal: 0,
    moreDismissed: false,
    ...overrides,
  };
}

function renderDrawer(props: Partial<ComponentProps<typeof SessionDrawer>> = {}) {
  const handlers = { onClose: vi.fn(), onChanged: vi.fn() };
  const all = {
    target,
    focus: 'title' as const,
    openCount: 1,
    fallback: current,
    revision: '1',
    now: NOW,
    surfaceOf: () => undefined,
    ...handlers,
    ...props,
  };
  const result = render(
    <ToastProvider>
      <DrawerLayout drawer={<SessionDrawer {...all} />}>
        <p>liste</p>
      </DrawerLayout>
    </ToastProvider>,
  );
  const rerender = (next: Partial<ComponentProps<typeof SessionDrawer>>) =>
    result.rerender(
      <ToastProvider>
        <DrawerLayout drawer={<SessionDrawer {...all} {...next} />}>
          <p>liste</p>
        </DrawerLayout>
      </ToastProvider>,
    );
  return { ...result, ...handlers, rerender };
}

function commands(): string[] {
  return invoke.mock.calls.map((call) => call[0] as string);
}

beforeEach(() => {
  invoke.mockReset();
});

describe('SessionDrawer', () => {
  it('loads the session without marking anything read', async () => {
    const unread = notification({ sessionId: 's-1', receipt: '7' });
    invoke.mockResolvedValue(panel({ active: [unread], activeTotal: 1 }));
    const { container } = renderDrawer();
    expect(await screen.findByText(/P1 · İzin isteği · .* · okunmadı/)).toBeVisible();
    expect(screen.getByRole('heading', { level: 2, name: 'klauvie' })).toHaveFocus();
    expect(commands()).toEqual(['session_notifications']);
    expect(invoke).toHaveBeenCalledWith('session_notifications', { session: target });
    await expectNoAxeViolations(container);
  });

  it('keeps "Oturuma git" off and explains why', async () => {
    invoke.mockResolvedValue(panel());
    renderDrawer();
    const go = screen.getByRole('button', { name: 'Oturuma git' });
    expect(go).toHaveAttribute('aria-disabled', 'true');
    expect(go).toHaveAccessibleDescription('Oturuma git, doğrulanana kadar kapalı.');
    await userEvent.click(go);
    expect(commands()).toEqual(['session_notifications']);
    expect(await screen.findByText('Bu oturum için açık bildirim yok.')).toBeVisible();
  });

  it('marks read and dismisses separately, then refreshes the dashboard', async () => {
    const unread = notification({ sessionId: 's-1', receipt: '9' });
    invoke.mockImplementation((command: string) =>
      command === 'session_notifications'
        ? Promise.resolve(panel({ active: [unread], activeTotal: 1 }))
        : Promise.resolve({ changed: true }),
    );
    const user = userEvent.setup();
    const { onChanged } = renderDrawer();
    await user.click(await screen.findByRole('button', { name: 'Okundu olarak işaretle' }));
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
    expect(invoke).toHaveBeenCalledWith('mark_read', { receipt: '9' });
    expect(commands()).not.toContain('dismiss');

    await user.click(screen.getByRole('button', { name: 'Kapat' }));
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(2));
    expect(invoke).toHaveBeenCalledWith('dismiss', { receipt: '9' });
  });

  it('shows a read note as read and does not send it again', async () => {
    const read = notification({ sessionId: 's-1', readAt: NOW - MINUTE });
    invoke.mockResolvedValue(panel({ active: [read], activeTotal: 1 }));
    renderDrawer();
    const button = await screen.findByRole('button', { name: 'Okundu' });
    expect(button).toHaveAttribute('aria-disabled', 'true');
    await userEvent.click(button);
    expect(commands()).not.toContain('mark_read');
  });

  it('tells a failed mutation and leaves the dashboard alone', async () => {
    const unread = notification({ sessionId: 's-1' });
    invoke
      .mockResolvedValueOnce(panel({ active: [unread], activeTotal: 1 }))
      .mockRejectedValueOnce({ kind: 'busy' });
    const { onChanged } = renderDrawer();
    await userEvent.click(await screen.findByRole('button', { name: 'Kapat' }));
    expect(
      await screen.findByText('Klauvie şu an meşgul. Biraz sonra yeniden dene.'),
    ).toBeVisible();
    expect(onChanged).not.toHaveBeenCalled();
  });

  it('focuses the notes heading or the technical details on request', async () => {
    invoke.mockResolvedValue(panel());
    const { rerender } = renderDrawer({ focus: 'notifications' });
    expect(screen.getByRole('heading', { name: /Vie'nin notu/ })).toHaveFocus();

    rerender({ focus: 'tech', openCount: 2 });
    const tech = screen.getByRole('button', { name: /Teknik ayrıntılar/ });
    expect(tech).toHaveFocus();
    expect(tech).toHaveAttribute('aria-expanded', 'true');
  });

  it('shows the surface only as a declaration in the technical details', async () => {
    invoke.mockResolvedValue(panel());
    renderDrawer({ focus: 'tech', surfaceOf: () => 'vsCodePanel' });
    const details = screen.getByRole('heading', { level: 3, name: 'Teknik ayrıntılar' })
      .parentElement as HTMLElement;
    expect(within(details).getByText(/VS Code paneli \(beyan\)/)).toBeVisible();
    expect(screen.getByText('Claude Code', { selector: '.dr-sub' })).toBeVisible();
    expect(screen.queryByText(/VS Code paneli/, { selector: '.dr-sub' })).toBeNull();
  });

  it('drops a response for a session that is no longer shown', async () => {
    let finish!: (view: SessionNotificationsView) => void;
    invoke.mockReturnValueOnce(new Promise((done) => (finish = done)));
    invoke.mockResolvedValueOnce(
      panel({ sessionId: 's-2', session: session({ sessionId: 's-2', projectName: 'ikinci' }) }),
    );
    const { rerender } = renderDrawer();
    rerender({ target: { provider: 'claude', sessionId: 's-2' }, fallback: undefined });
    expect(await screen.findByRole('heading', { level: 2, name: 'ikinci' })).toBeVisible();

    finish(panel({ active: [notification({ sessionId: 's-1' })], activeTotal: 1 }));
    await new Promise((done) => setTimeout(done, 0));
    expect(screen.getByRole('heading', { level: 2, name: 'ikinci' })).toBeVisible();
    expect(screen.getByText('Bu oturum için açık bildirim yok.')).toBeVisible();
  });

  it('offers a retry when the panel cannot load', async () => {
    invoke.mockRejectedValueOnce({ kind: 'timeout' }).mockResolvedValueOnce(panel());
    renderDrawer();
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Yanıt zamanında gelmedi. Yeniden dene.');
    await userEvent.click(within(alert).getByRole('button', { name: 'Yeniden dene' }));
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
  });
});
