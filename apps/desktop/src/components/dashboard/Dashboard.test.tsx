import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ComponentProps } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { DashboardView, NotificationItem } from '../../api/types';
import { expectNoAxeViolations } from '../../test/axe';
import {
  MINUTE,
  NOW,
  counts,
  dashboard,
  notification,
  permission,
  question,
  questions,
  session,
} from '../../test/factories';
import { ToastProvider } from '../ui';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const { Dashboard } = await import('./Dashboard');
const { PREVIEW_DELAY_MS, PREVIEW_LEAVE_MS } = await import('./Desk');

const waiting = session({ sessionId: 's-wait', projectName: 'klauvie' });
const review = session({
  provider: 'codex',
  sessionId: 's-review',
  projectName: 'notlar-api',
  projectKey: 'c:\\work\\notlar-api',
  state: { kind: 'readyToReview' },
});

function populated(overrides: Partial<DashboardView> = {}): DashboardView {
  return dashboard({
    sections: { waiting: [waiting], review: [review] },
    sessionCounts: counts([waiting, review]),
    ...overrides,
  });
}

function renderDashboard(props: Partial<ComponentProps<typeof Dashboard>> = {}) {
  const handlers = {
    onOpen: vi.fn(),
    onShowMore: vi.fn(),
    onClearFilter: vi.fn(),
    onIntegrations: vi.fn(),
    onHistory: vi.fn(),
  };
  const result = render(
    <ToastProvider>
      <Dashboard view={populated()} now={NOW} selectedKey={null} {...handlers} {...props} />
    </ToastProvider>,
  );
  return { ...result, ...handlers };
}

const groupTitles = () =>
  within(screen.getByRole('group', { name: 'Projelere göre oturumlar' }))
    .getAllByRole('region')
    .map((region) => region.getAttribute('aria-label'));

beforeEach(() => {
  invoke.mockReset();
});

describe('Dashboard', () => {
  it('shows §10.3 when no provider has a session yet', async () => {
    const { container, onIntegrations } = renderDashboard({ view: dashboard() });
    expect(screen.getByText('Henüz oturum yok.')).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'Masa boş, okunmamış not yok.' })).toBeVisible();
    await userEvent.click(screen.getByRole('button', { name: 'Entegrasyonları kontrol et' }));
    expect(onIntegrations).toHaveBeenCalled();
    await expectNoAxeViolations(container);
  });

  it('groups open sessions by project, most urgent first, with a P1 frame on waiting cards', async () => {
    const { container } = renderDashboard();
    const headings = screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent);
    expect(headings).toEqual(['Masa boş, okunmamış not yok.', 'Açık oturumlar2']);
    const groups = groupTitles();
    expect(groups).toEqual(['klauvie', 'notlar-api']);
    const card = screen.getByRole('article', { name: 'klauvie' });
    expect(card).toHaveClass('card-p1');
    expect(within(card).getByText('İzin bekliyor')).toBeInTheDocument();
    expect(screen.getByRole('article', { name: 'notlar-api' })).not.toHaveClass('card-p1');
    // No category tabs any more.
    expect(screen.queryByRole('tablist')).toBeNull();
    await expectNoAxeViolations(container);
  });

  it('folds a project group on its own', async () => {
    renderDashboard();
    const toggle = within(screen.getByRole('region', { name: 'klauvie' })).getAllByRole(
      'button',
    )[0]!;
    expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await userEvent.click(toggle);
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    expect(screen.queryByRole('article', { name: 'klauvie' })).toBeNull();
    expect(screen.getByRole('article', { name: 'notlar-api' })).toBeVisible();
  });

  it('keeps namesake projects from different folders apart', () => {
    const other = session({
      sessionId: 's-other',
      projectKey: 'd:\\elsewhere\\klauvie',
      lastSeenAt: NOW,
    });
    renderDashboard({
      view: dashboard({
        sections: { waiting: [waiting, other] },
        sessionCounts: counts([waiting, other]),
      }),
    });
    const groups = groupTitles();
    // The newer d:\\ session leads; the numbers follow the folders, not the order.
    expect(groups).toEqual(['klauvie (2)', 'klauvie (1)']);
  });

  it('lists the running subagents by name behind a toggle', async () => {
    const busy = session({
      sessionId: 's-busy',
      state: { kind: 'activityObserved' },
      agents: [
        { kind: 'subagent', name: 'code-reviewer' },
        { kind: 'workflow', name: null },
      ],
    });
    renderDashboard({
      view: dashboard({ sections: { activity: [busy] }, sessionCounts: counts([busy]) }),
    });
    const toggle = screen.getByRole('button', { name: '2 alt ajan' });
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await userEvent.click(toggle);
    const list = screen.getByRole('list', { name: 'Çalışan alt ajanlar' });
    expect(
      within(list)
        .getAllByRole('listitem')
        .map((li) => li.textContent),
    ).toEqual(['code-reviewer', 'İş akışı']);
  });

  it('derives desk notes from unread notifications only, one per session', async () => {
    const view = populated({
      notifications: [
        notification({ sessionId: 's-wait', createdAt: NOW - 2 * MINUTE }),
        notification({ sessionId: 's-wait', priority: 'p2', kind: { kind: 'readyToReview' } }),
        notification({
          provider: 'codex',
          sessionId: 's-review',
          priority: 'p2',
          kind: { kind: 'readyToReview' },
        }),
        notification({ sessionId: 's-old', readAt: NOW - MINUTE }),
      ],
    });
    const { container, onOpen } = renderDashboard({ view });
    expect(
      screen.getByRole('heading', { name: 'Hey Boss! Bunlara bir bakalım mı?' }),
    ).toBeVisible();
    const notes = within(screen.getByRole('list', { name: /Vie'nin notları/ })).getAllByRole(
      'button',
    );
    expect(notes).toHaveLength(2);
    expect(notes[0]).toHaveAccessibleName(
      /^klauvie .*İzin bekliyor .*\. Claude Code\. Ayrıntıyı aç$/,
    );
    await userEvent.click(notes[1]!);
    expect(onOpen).toHaveBeenCalledWith({ provider: 'codex', sessionId: 's-review' });
    await expectNoAxeViolations(container);
  });

  it('says no session is open and offers the history when there is one', async () => {
    const ended = session({ sessionId: 's-end', projectName: 'eski', lifecycle: 'ended' });
    const { onHistory } = renderDashboard({
      view: dashboard({ sections: { other: [ended] }, sessionCounts: counts([ended]) }),
    });
    expect(screen.getByText('Şu an açık oturum yok.')).toBeVisible();
    expect(screen.queryByRole('article', { name: 'eski' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Geçmiş oturumları aç' }));
    expect(onHistory).toHaveBeenCalled();
  });

  it('offers to clear an empty provider filter', async () => {
    const { onClearFilter } = renderDashboard({
      view: dashboard({ provider: 'codex', sessionCounts: counts([waiting]) }),
    });
    expect(screen.getByText('Bu filtreyle eşleşen oturum yok.')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Filtreyi temizle' }));
    expect(onClearFilter).toHaveBeenCalled();
  });

  it('keeps the sessions of the previous run folded apart', async () => {
    const stale = session({ sessionId: 's-stale', projectName: 'eski', freshness: 'lastKnown' });
    renderDashboard({
      view: dashboard({
        sections: { waiting: [waiting], lastKnown: [stale] },
        sessionCounts: counts([waiting, stale]),
      }),
    });
    const toggle = screen.getByRole('button', { name: /Son görülen/ });
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    expect(screen.queryByRole('article', { name: 'eski' })).toBeNull();
    await userEvent.click(toggle);
    expect(screen.getByRole('article', { name: 'eski' })).toBeVisible();
  });

  it('clears a session from the list without deleting it', async () => {
    const user = userEvent.setup();
    invoke.mockResolvedValueOnce({ changed: true });
    renderDashboard();
    await user.click(screen.getByRole('button', { name: 'klauvie için seçenekler' }));
    expect(screen.queryByRole('menuitem', { name: 'Geçmişten sil' })).toBeNull();
    await user.click(screen.getByRole('menuitem', { name: 'Oturumu temizle' }));
    expect(invoke).toHaveBeenCalledWith('hide_session', {
      session: { provider: 'claude', sessionId: 's-wait' },
    });
    expect(
      await screen.findByText('Oturum listeden kaldırıldı. Yeni bir hareket olursa geri gelir.'),
    ).toBeVisible();
  });

  it('opens a card on its title and from the menu shortcuts', async () => {
    const user = userEvent.setup();
    const { onOpen } = renderDashboard();
    await user.click(screen.getByRole('button', { name: 'klauvie' }));
    expect(onOpen).toHaveBeenLastCalledWith({ provider: 'claude', sessionId: 's-wait' });
    await user.click(screen.getByRole('button', { name: 'klauvie için seçenekler' }));
    await user.click(screen.getByRole('menuitem', { name: 'Bu oturumun bildirimleri' }));
    expect(onOpen).toHaveBeenLastCalledWith(
      { provider: 'claude', sessionId: 's-wait' },
      'notifications',
    );
  });

  it("shows the provider's title until the user gives a name, and offers it as the fallback", async () => {
    const user = userEvent.setup();
    const titled = { ...waiting, title: 'Fix the login' };
    renderDashboard({
      view: dashboard({ sections: { waiting: [titled] }, sessionCounts: counts([titled]) }),
    });
    expect(screen.getAllByText('Claude Code · Fix the login')[0]).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'klauvie için seçenekler' }));
    await user.click(screen.getByRole('menuitem', { name: 'Yeniden adlandır' }));
    const input = screen.getByRole('textbox', { name: 'Ad' });
    // The field holds the user's own name only; the title is what an empty field brings back.
    expect(input).toHaveValue('');
    expect(input).toHaveAttribute('placeholder', 'Fix the login');
  });

  it('shows the session number, never a provider id, and renames from the menu', async () => {
    const user = userEvent.setup();
    renderDashboard();
    expect(screen.getAllByText('Claude Code · Oturum 1')[0]).toBeVisible();
    expect(screen.queryByText(/s-wait/)).toBeNull();

    await user.click(screen.getByRole('button', { name: 'klauvie için seçenekler' }));
    await user.click(screen.getByRole('menuitem', { name: 'Yeniden adlandır' }));
    const dialog = screen.getByRole('dialog', { name: 'Oturumu yeniden adlandır' });
    const input = within(dialog).getByRole('textbox', { name: 'Ad' });
    expect(input).toHaveFocus();
    expect(input).toHaveAttribute('placeholder', 'Oturum 1');

    invoke.mockRejectedValueOnce({ kind: 'invalidInput', field: 'name' });
    await user.type(input, 'Ödeme akışı');
    await user.click(within(dialog).getByRole('button', { name: 'Kaydet' }));
    expect(invoke).toHaveBeenLastCalledWith('rename_session', {
      session: { provider: 'claude', sessionId: 's-wait' },
      name: 'Ödeme akışı',
    });
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('En fazla 64 karakter');
    expect(input).toHaveAttribute('aria-invalid', 'true');

    // Blank text removes the name; the dialog closes on success.
    invoke.mockResolvedValueOnce({ changed: true });
    await user.clear(input);
    await user.type(input, '   {Enter}');
    expect(invoke).toHaveBeenLastCalledWith('rename_session', {
      session: { provider: 'claude', sessionId: 's-wait' },
      name: null,
    });
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('sends only ids to open a folder and reports failures in a toast', async () => {
    invoke.mockRejectedValueOnce({ kind: 'folder', reason: 'networkLocation' });
    renderDashboard();
    await userEvent.click(screen.getByRole('button', { name: 'Klasörü aç: klauvie' }));
    expect(invoke).toHaveBeenCalledWith('open_workspace_folder', {
      session: { provider: 'claude', sessionId: 's-wait' },
    });
    expect(await screen.findByText('Ağ konumları güvenlik nedeniyle açılmıyor.')).toBeVisible();
  });
});

describe('Desk note content (KL-010)', () => {
  const asking = session({
    sessionId: 's-ask',
    projectName: 'soru-projesi',
    state: { kind: 'needsAttention', attention: 'question' },
  });
  const askNote = (overrides: Partial<NotificationItem> = {}) =>
    notification({
      sessionId: 's-ask',
      kind: { kind: 'needsAttention', attention: 'question' },
      ...overrides,
    });
  const deskButtons = () =>
    within(screen.getByRole('list', { name: /Vie'nin notları/ })).getAllByRole('button');

  it('previews the question in place of Vie’s sentence, as received', async () => {
    const view = dashboard({
      sections: { waiting: [asking] },
      sessionCounts: counts([asking]),
      notifications: [
        askNote({
          content: questions([question({ text: 'Which cache?' }), question({ text: 'Second?' })]),
        }),
      ],
    });
    const { container } = renderDashboard({ view });
    const [note] = deskButtons();
    expect(within(note!).getByText('Which cache?')).toBeVisible();
    expect(within(note!).getByText('+1 soru daha')).toBeVisible();
    expect(within(note!).queryByText('Sana bir sorusu var.')).toBeNull();
    expect(note).toHaveAccessibleName(
      /^soru-projesi Which cache\? \+1 soru daha Yanıtını bekliyor .*\. Claude Code\. Ayrıntıyı aç$/,
    );
    await expectNoAxeViolations(container);
  });

  it('summarises a permission safely and keeps Vie’s sentence without content', () => {
    const plain = session({ sessionId: 's-plain', projectName: 'duz' });
    const view = dashboard({
      sections: { waiting: [waiting, plain] },
      sessionCounts: counts([waiting, plain]),
      notifications: [
        notification({ sessionId: 's-wait', content: permission() }),
        notification({ sessionId: 's-plain', createdAt: NOW - 20 * MINUTE }),
      ],
    });
    renderDashboard({ view });
    const [first, second] = deskButtons();
    expect(within(first!).getByText('Bash · cargo')).toBeVisible();
    expect(within(second!).getByText('İznini bekliyor. Karar senin.')).toBeVisible();
  });

  it('marks a note from the previous run as last known and drops the waiting sentence', () => {
    const stale = { ...asking, freshness: 'lastKnown' as const };
    const view = dashboard({
      sections: { waiting: [], lastKnown: [stale] },
      sessionCounts: counts([stale]),
      notifications: [askNote()],
    });
    renderDashboard({ view });
    const [note] = deskButtons();
    expect(within(note!).getByText('Yeniden başlatmadan önce: yanıtını bekliyordu')).toBeVisible();
    expect(within(note!).queryByText('Sana bir sorusu var.')).toBeNull();
    expect(within(note!).queryByText('Yanıtını bekliyor')).toBeNull();
  });
});

describe('Desk note hover preview', () => {
  const asking = session({
    sessionId: 's-ask',
    projectName: 'soru-projesi',
    state: { kind: 'needsAttention', attention: 'question' },
  });
  const viewWith = (content: NotificationItem['content']) =>
    dashboard({
      sections: { waiting: [asking] },
      sessionCounts: counts([asking]),
      notifications: [
        notification({
          sessionId: 's-ask',
          kind: { kind: 'needsAttention', attention: 'question' },
          content,
        }),
      ],
    });
  const noteButton = () =>
    within(screen.getByRole('list', { name: /Vie'nin notları/ })).getAllByRole('button')[0]!;
  const wait = (ms: number) => act(() => vi.advanceTimersByTime(ms));

  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('opens after about 350 ms of hover, never before, and closes on leave', () => {
    renderDashboard({
      view: viewWith(questions([question({ text: 'Which cache?' }), question({ text: 'Two?' })])),
    });
    fireEvent.pointerEnter(noteButton(), { pointerType: 'mouse' });
    wait(349);
    expect(screen.queryByRole('tooltip')).toBeNull();
    wait(1);
    const tip = screen.getByRole('tooltip');
    expect(within(tip).getByText('Which cache?')).toBeVisible();
    expect(within(tip).getAllByText('SQLite').length).toBeGreaterThan(0);
    expect(within(tip).getAllByText('One local file').length).toBeGreaterThan(0);
    expect(noteButton()).toHaveAttribute('aria-describedby', tip.id);
    fireEvent.pointerLeave(noteButton());
    wait(PREVIEW_LEAVE_MS);
    expect(screen.queryByRole('tooltip')).toBeNull();
    expect(noteButton()).not.toHaveAttribute('aria-describedby');
  });

  it('stays open while the pointer moves onto the preview, closes when it leaves, and Esc closes it', () => {
    renderDashboard({ view: viewWith(questions([question({ text: 'Which cache?' })])) });
    fireEvent.pointerEnter(noteButton(), { pointerType: 'mouse' });
    wait(PREVIEW_DELAY_MS);
    const tip = screen.getByRole('tooltip');
    // Leaving the note for the preview: nothing closes, even well past the grace period.
    fireEvent.pointerLeave(noteButton());
    fireEvent.pointerEnter(tip);
    wait(PREVIEW_LEAVE_MS * 4);
    expect(screen.getByRole('tooltip')).toBeVisible();
    // Esc closes it with the pointer still on it, and the panel's own handlers never see the key.
    const outer = vi.fn();
    document.addEventListener('keydown', outer);
    fireEvent.keyDown(document.body, { key: 'Escape' });
    document.removeEventListener('keydown', outer);
    expect(screen.queryByRole('tooltip')).toBeNull();
    expect(outer).not.toHaveBeenCalled();

    fireEvent.pointerEnter(noteButton(), { pointerType: 'mouse' });
    wait(PREVIEW_DELAY_MS);
    fireEvent.pointerLeave(noteButton());
    fireEvent.pointerEnter(screen.getByRole('tooltip'));
    fireEvent.pointerLeave(screen.getByRole('tooltip'));
    wait(PREVIEW_LEAVE_MS);
    expect(screen.queryByRole('tooltip')).toBeNull();
  });

  it('shows a permission, opens on keyboard focus and closes on Escape', () => {
    renderDashboard({ view: viewWith(permission()) });
    act(() => noteButton().focus());
    expect(noteButton()).toHaveFocus();
    const tip = screen.getByRole('tooltip');
    expect(within(tip).getByText(/Bash/)).toBeVisible();
    fireEvent.keyDown(noteButton(), { key: 'Escape' });
    expect(screen.queryByRole('tooltip')).toBeNull();
  });

  it('hover and focus never read or dismiss the note', () => {
    renderDashboard({ view: viewWith(permission()) });
    fireEvent.pointerEnter(noteButton(), { pointerType: 'mouse' });
    wait(1000);
    expect(screen.getByRole('tooltip')).toBeVisible();
    fireEvent.pointerLeave(noteButton());
    wait(PREVIEW_LEAVE_MS);
    expect(screen.queryByRole('tooltip')).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });

  it('shows no preview for a note without content', () => {
    renderDashboard({ view: viewWith(null) });
    fireEvent.pointerEnter(noteButton(), { pointerType: 'mouse' });
    wait(1000);
    expect(screen.queryByRole('tooltip')).toBeNull();
  });
});
