import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ComponentProps } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { NotificationItem, SessionNotificationsView, SessionRef } from '../../api/types';
import { expectNoAxeViolations } from '../../test/axe';
import {
  MINUTE,
  NOW,
  notification,
  permission,
  question,
  questions,
  session,
} from '../../test/factories';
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
  it('loads the session and marks its unread notes read, once per opening', async () => {
    const unread = notification({ sessionId: 's-1', receipt: '7' });
    const seen = notification({ sessionId: 's-1', receipt: '8', readAt: NOW - MINUTE });
    invoke.mockImplementation((command: string) =>
      command === 'session_notifications'
        ? Promise.resolve(panel({ active: [unread, seen], activeTotal: 2 }))
        : Promise.resolve({ affected: 1, complete: true }),
    );
    const { container, onChanged, rerender } = renderDrawer();
    expect(await screen.findByText(/P1 · İzin isteği · .* · okunmadı/)).toBeVisible();
    expect(screen.getByRole('heading', { level: 2, name: 'klauvie' })).toHaveFocus();
    expect(invoke).toHaveBeenCalledWith('session_notifications', { session: target });
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
    // Only the unread note, by receipt; reading never answers or dismisses anything.
    expect(invoke).toHaveBeenCalledWith('change_notifications', {
      change: { action: 'markRead', target: { kind: 'receipts', receipts: ['7'] } },
    });
    expect(commands()).not.toContain('dismiss');

    // A newer revision of the same opening refetches but marks nothing again.
    rerender({ revision: '2' });
    await waitFor(() =>
      expect(commands().filter((name) => name === 'session_notifications').length).toBe(3),
    );
    expect(commands().filter((name) => name === 'change_notifications')).toHaveLength(1);
    await expectNoAxeViolations(container);
  });

  it('says so when the notes could not be marked read, and leaves the dashboard alone', async () => {
    const unread = notification({ sessionId: 's-1', receipt: '7' });
    invoke.mockImplementation((command: string) =>
      command === 'session_notifications'
        ? Promise.resolve(panel({ active: [unread], activeTotal: 1 }))
        : Promise.reject({ kind: 'busy' }),
    );
    const { onChanged } = renderDrawer();
    expect(
      await screen.findByText('Klauvie şu an meşgul. Biraz sonra yeniden dene.'),
    ).toBeVisible();
    expect(onChanged).not.toHaveBeenCalled();
  });

  it('goes to the session once at a time, by its id, and changes nothing else', async () => {
    let finish: (value: null) => void = () => undefined;
    invoke.mockImplementation((command: string) =>
      command === 'open_session'
        ? new Promise((resolve) => (finish = resolve))
        : Promise.resolve(panel()),
    );
    const { onChanged } = renderDrawer();
    const go = screen.getByRole('button', { name: 'Oturuma git' });
    const hint = 'Bu sohbeti VS Code penceresinde gösterir. Mesaj göndermez.';
    expect(go).toHaveAccessibleDescription(hint);
    await userEvent.click(go);
    expect(go).toHaveAccessibleDescription('Sohbet VS Code’da aranıyor…');
    await userEvent.click(go);
    expect(invoke).toHaveBeenCalledWith('open_session', { session: target });
    expect(commands()).toEqual(['session_notifications', 'open_session']);
    finish(null);
    await waitFor(() => expect(go).toHaveAccessibleDescription(hint));
    expect(go).not.toHaveAttribute('aria-disabled');
    expect(onChanged).not.toHaveBeenCalled();
  });

  it('says why the session was not shown until the next try or opening', async () => {
    let reason = 'ambiguous';
    invoke.mockImplementation((command: string) =>
      command === 'open_session'
        ? Promise.reject({ kind: 'session', reason })
        : Promise.resolve(panel()),
    );
    const { container, rerender } = renderDrawer();
    const go = () => screen.getByRole('button', { name: 'Oturuma git' });
    await userEvent.click(go());
    expect(await screen.findByText(/^Bu proje birden çok pencerede açık\./)).toBeVisible();
    await expectNoAxeViolations(container);
    reason = 'noWindow';
    await userEvent.click(go());
    expect(await screen.findByText(/^Bu proje VS Code’da açık değil\./)).toBeVisible();
    rerender({ openCount: 2 });
    expect(go()).toHaveAccessibleDescription(/Mesaj göndermez/);
  });

  it('dismisses without marking read by hand, then refreshes the dashboard', async () => {
    const unread = notification({ sessionId: 's-1', receipt: '9' });
    invoke.mockImplementation((command: string) =>
      command === 'session_notifications'
        ? Promise.resolve(panel({ active: [unread], activeTotal: 1 }))
        : command === 'change_notifications'
          ? Promise.resolve({ affected: 1, complete: true })
          : Promise.resolve({ changed: true }),
    );
    const user = userEvent.setup();
    const { onChanged } = renderDrawer();
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
    // Opening the panel is reading, so a slip has no button for it.
    expect(screen.queryByRole('button', { name: /okundu/i })).toBeNull();
    expect(commands()).not.toContain('dismiss');

    await user.click(screen.getByRole('button', { name: 'Kapat' }));
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(2));
    expect(invoke).toHaveBeenCalledWith('dismiss', { receipt: '9' });
  });

  it('shows a read note as read and changes nothing', async () => {
    const read = notification({ sessionId: 's-1', readAt: NOW - MINUTE });
    invoke.mockResolvedValue(panel({ active: [read], activeTotal: 1 }));
    renderDrawer();
    expect(await screen.findByText(/P1 · İzin isteği · .* · okundu /)).toBeVisible();
    expect(commands()).toEqual(['session_notifications']);
  });

  it('tells a failed mutation and leaves the dashboard alone', async () => {
    const read = notification({ sessionId: 's-1', readAt: NOW - MINUTE });
    invoke.mockImplementation((command: string) =>
      command === 'session_notifications'
        ? Promise.resolve(panel({ active: [read], activeTotal: 1 }))
        : Promise.reject({ kind: 'busy' }),
    );
    const { onChanged } = renderDrawer();
    await userEvent.click(await screen.findByRole('button', { name: 'Kapat' }));
    expect(
      await screen.findByText('Klauvie şu an meşgul. Biraz sonra yeniden dene.'),
    ).toBeVisible();
    expect(onChanged).not.toHaveBeenCalled();
  });

  it('focuses the notes heading on request', async () => {
    invoke.mockResolvedValue(panel());
    renderDrawer({ focus: 'notifications' });
    expect(screen.getByRole('heading', { name: /Vie'nin notu/ })).toHaveFocus();
  });

  it('names the provider and the session, never ids, paths or domain states', async () => {
    invoke.mockResolvedValue(panel());
    const { container } = renderDrawer();
    expect(
      await screen.findByText('Claude Code · Oturum 1', { selector: '.dr-sub' }),
    ).toBeVisible();
    expect(screen.queryByText(/Teknik ayrıntılar/)).toBeNull();
    expect(container.ownerDocument.body.textContent).not.toMatch(/NeedsAttention|LiveVerified/);
    expect(container.ownerDocument.body.textContent).not.toContain(target.sessionId);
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

describe('SessionDrawer notification content (KL-010)', () => {
  const asking = session({
    sessionId: 's-1',
    state: { kind: 'needsAttention', attention: 'question' },
  });
  const asked = (overrides: Partial<NotificationItem> = {}) =>
    notification({
      sessionId: 's-1',
      kind: { kind: 'needsAttention', attention: 'question' },
      content: questions(
        [
          question(),
          question({
            header: null,
            text: 'Which checks should run?',
            options: [{ label: 'Lint', description: null }],
            multiSelect: null,
          }),
        ],
        true,
      ),
      ...overrides,
    });

  it('shows every question and its options read-only while the session waits', async () => {
    invoke.mockResolvedValue(panel({ session: asking, active: [asked()], activeTotal: 1 }));
    const { container } = renderDrawer({ fallback: asking });
    const content = await screen.findByRole('region', { name: 'Yanıtını bekleyen 2 soru' });
    expect(within(content).getByText('Storage')).toBeVisible();
    expect(within(content).getByText('Which storage should the cache use?')).toBeVisible();
    expect(within(content).getByText('Which checks should run?')).toBeVisible();
    const [first, second] = within(content).getAllByRole('list', { name: 'Seçenekler' });
    expect(
      within(first!)
        .getAllByRole('listitem')
        .map((li) => li.textContent),
    ).toEqual(['SQLite One local file', 'Memory']);
    expect(within(second!).getByText('Lint')).toBeVisible();
    // The mode is shown only where the provider states it (Codex has no such field).
    expect(within(content).getAllByText('Tek seçenek seçilebilir')).toHaveLength(1);
    expect(within(content).getByText(/^Kısaltıldı\./)).toBeVisible();
    expect(within(content).getByText(/^Yalnızca bilgi için\./)).toBeVisible();
    // Read-only: nothing in the content answers; the one button copies.
    expect(within(content).getAllByRole('button')).toHaveLength(1);
    expect(within(content).getByRole('button', { name: 'Kopyala' })).toBeVisible();
    expect(within(content).queryAllByRole('checkbox')).toHaveLength(0);
    expect(screen.getByText(/^Sana bir sorusu var\./)).toBeVisible();
    await expectNoAxeViolations(container);
  });

  it.each([
    [() => Promise.resolve(), 'Kopyalandı.'],
    [() => Promise.reject(new Error('denied')), 'Kopyalanamadı. Metni seçip kendin kopyala.'],
  ])('copies the questions and says how it went', async (write, message) => {
    const writeText = vi.fn(write);
    const user = userEvent.setup();
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText } });
    invoke.mockResolvedValue(panel({ session: asking, active: [asked()], activeTotal: 1 }));
    renderDrawer({ fallback: asking });
    const content = await screen.findByRole('region', { name: 'Yanıtını bekleyen 2 soru' });
    await user.click(within(content).getByRole('button', { name: 'Kopyala' }));
    expect(await within(content).findByText(message)).toBeVisible();
    expect(writeText).toHaveBeenCalledExactlyOnceWith(
      expect.stringContaining('Which checks should run?\n- Lint'),
    );
    Reflect.deleteProperty(navigator, 'clipboard');
  });

  it('presents only the newest request as the current wait', async () => {
    const waiting = session({
      sessionId: 's-1',
      state: { kind: 'needsAttention', attention: 'permission' },
    });
    const older = asked({ receipt: '1', createdAt: NOW - 2 * MINUTE });
    const newer = notification({
      sessionId: 's-1',
      receipt: '2',
      createdAt: NOW - MINUTE,
      kind: { kind: 'needsAttention', attention: 'permission' },
      content: permission(),
    });
    invoke.mockResolvedValue(panel({ session: waiting, active: [older, newer], activeTotal: 2 }));
    renderDrawer({ fallback: waiting });
    expect(await screen.findByRole('region', { name: 'Sorduğu 2 soru' })).toBeVisible();
    expect(screen.getByRole('region', { name: 'Beklediği izin' })).toBeVisible();
    expect(screen.queryByText('Yanıtını bekliyor')).toBeNull();
    expect(screen.getByText(/^P1 · Soru · /)).toBeVisible();
    expect(screen.queryByText(/Sana bir sorusu var/)).toBeNull();
    expect(screen.getByText(/^İznini bekliyor\./)).toBeVisible();
  });

  it('speaks in the past tense once the session has moved on', async () => {
    const moved = session({ sessionId: 's-1', state: { kind: 'readyToReview' } });
    invoke.mockResolvedValue(panel({ session: moved, active: [asked()], activeTotal: 1 }));
    renderDrawer({ fallback: moved });
    expect(await screen.findByRole('region', { name: 'Sorduğu 2 soru' })).toBeVisible();
    expect(screen.queryByText(/Sana bir sorusu var/)).toBeNull();
    expect(screen.queryByText(/bekleyen/)).toBeNull();
  });

  it('marks the content of a session from the previous run as last known', async () => {
    const stale = { ...asking, freshness: 'lastKnown' as const };
    invoke.mockResolvedValue(panel({ session: stale, active: [asked()], activeTotal: 1 }));
    renderDrawer({ fallback: stale });
    expect(
      await screen.findByRole('region', { name: 'Yeniden başlatmadan önce sorulan 2 soru' }),
    ).toBeVisible();
    expect(screen.queryByText(/Sana bir sorusu var/)).toBeNull();
  });

  it('shows a dismissed permission as a safe summary in the past tense', async () => {
    const dismissed = notification({
      sessionId: 's-1',
      dismissedAt: NOW - MINUTE,
      readAt: NOW - MINUTE,
      content: permission({
        tool: 'Edit',
        operation: 'fileEdit',
        program: null,
        target: 'a.rs',
        detail: null,
      }),
    });
    invoke.mockResolvedValue(
      panel({ session: current, dismissed: [dismissed], dismissedTotal: 1 }),
    );
    const user = userEvent.setup();
    renderDrawer();
    await user.click(await screen.findByRole('button', { name: /Kapatılanlar/ }));
    const content = screen.getByRole('region', { name: 'İstediği izin' });
    const rows = within(content)
      .getAllByRole('term')
      .map((term) => `${term.textContent}: ${term.nextElementSibling?.textContent}`);
    expect(rows).toEqual(['Araç: Edit', 'İşlem: Dosya düzenleme', 'Dosya: a.rs']);
    expect(within(content).queryByText(/^Kısaltıldı/)).toBeNull();
  });

  it('keeps the generic note when there is no content', async () => {
    const plain = notification({ sessionId: 's-1' });
    invoke.mockResolvedValue(panel({ active: [plain], activeTotal: 1 }));
    renderDrawer();
    expect(await screen.findByText(/^İznini bekliyor\. Karar senin\./)).toBeVisible();
    expect(screen.queryByRole('region', { name: /izin|soru/ })).toBeNull();
  });
});
