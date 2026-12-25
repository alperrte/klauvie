import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type {
  CenterCounts,
  CenterItem,
  CenterQuery,
  CenterView,
  ChangeOutcome,
  NotificationChange,
  SessionRef,
} from '../../api/types';
import { setLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
import { MINUTE, NOW, notification, permission, questions } from '../../test/factories';
import { ToastProvider } from '../ui';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const { Notifications } = await import('./Notifications');

const DAY = 24 * 60 * MINUTE;

function entry(
  project: string | null,
  overrides: Parameters<typeof notification>[0] = {},
): CenterItem {
  return { notification: notification(overrides), projectName: project };
}

const asked = entry('klauvie', {
  kind: { kind: 'needsAttention', attention: 'question' },
  content: questions(),
});
const allowed = entry('billing', {
  provider: 'codex',
  createdAt: NOW - 5 * MINUTE,
  readAt: NOW - MINUTE,
  content: permission(),
});
const older = entry('klauvie', {
  kind: { kind: 'readyToReview' },
  createdAt: NOW - DAY - 60 * MINUTE,
  dismissedAt: NOW - DAY,
});
const ROWS = [allowed, asked, older];

const COUNTS: CenterCounts = { unread: 1, read: 1, dismissed: 1 };

function centerView(overrides: Partial<CenterView> = {}): CenterView {
  return {
    revision: '1',
    items: ROWS,
    total: ROWS.length,
    more: false,
    canGrow: true,
    through: '900',
    counts: COUNTS,
    totals: COUNTS,
    projects: [
      { name: 'billing', count: 1 },
      { name: 'klauvie', count: 2 },
    ],
    ...overrides,
  };
}

interface Backend {
  view: CenterView;
  queries: CenterQuery[];
  changes: NotificationChange[];
  outcome: ChangeOutcome;
  /** The sessions asked for, and what the backend answers. */
  opened: SessionRef[];
  openSession: () => Promise<unknown>;
}

function backend(view: CenterView = centerView()): Backend {
  const state: Backend = {
    view,
    queries: [],
    changes: [],
    outcome: { affected: 1, complete: true },
    opened: [],
    openSession: () => Promise.resolve(null),
  };
  invoke.mockImplementation((command: string, args: Record<string, unknown>) => {
    if (command === 'notification_center') {
      state.queries.push(args.query as CenterQuery);
      return Promise.resolve(state.view);
    }
    if (command === 'change_notifications') {
      state.changes.push(args.change as NotificationChange);
      return Promise.resolve(state.outcome);
    }
    if (command === 'open_session') {
      state.opened.push(args.session as SessionRef);
      return state.openSession();
    }
    return Promise.reject(new Error(`unexpected command ${command}`));
  });
  return state;
}

const last = <T,>(list: T[]): T => list[list.length - 1] as T;

async function renderCenter(state: Backend = backend()) {
  const props = { onOpen: vi.fn(), onChanged: vi.fn() };
  const result = render(
    <ToastProvider>
      <Notifications revision="1" now={NOW} selectedKey={null} {...props} />
    </ToastProvider>,
  );
  await screen.findByRole('list', { name: 'Today' });
  return { ...result, ...props, state, user: userEvent.setup() };
}

const rowBoxes = () => screen.getAllByRole('checkbox', { name: /^Select: / });

beforeEach(() => {
  invoke.mockReset();
  setLanguagePreference('en');
});

describe('Notifications list', () => {
  it('shows the stored history grouped by day with real content previews', async () => {
    await renderCenter();
    expect(screen.getByRole('list', { name: 'Today' })).toBeInTheDocument();
    expect(screen.getByRole('list', { name: 'Yesterday' })).toBeInTheDocument();
    // The question and the permission text are the provider's, shown as received.
    expect(screen.getByText('Which storage should the cache use?')).toBeInTheDocument();
    expect(screen.getByText(/Bash · cargo/)).toBeInTheDocument();
    expect(screen.getByText('3 notifications')).toBeInTheDocument();
  });

  it('has two tabs, New and Earlier, and counts read and dismissed together under Earlier', async () => {
    await renderCenter();
    expect(screen.getByRole('radio', { name: 'New, 1 notification' })).toBeChecked();
    expect(screen.getByRole('radio', { name: 'Earlier, 2 notifications' })).toBeInTheDocument();
    expect(screen.getAllByRole('radio')).toHaveLength(2);
  });

  it('asks the backend for a first window only, never the whole history', async () => {
    const { state } = await renderCenter();
    expect(state.queries[0]?.limit).toBe(50);
    expect(state.queries[0]?.filter.status).toBe('unread');
  });

  it('shows more in controlled steps', async () => {
    const state = backend(centerView({ more: true, total: 120 }));
    const { user } = await renderCenter(state);
    expect(screen.getByText('Showing 3 of 120')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Show more' }));
    await waitFor(() => expect(last(state.queries).limit).toBe(100));
  });

  it('says plainly when the window cannot grow further', async () => {
    await renderCenter(backend(centerView({ more: true, canGrow: false, total: 900 })));
    expect(screen.getByText(/Showing the newest 3/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Show more' })).not.toBeInTheDocument();
  });

  it('expands a row to its saved content and shows the generic text when there is none', async () => {
    const { user } = await renderCenter();
    const [withContent] = screen.getAllByRole('button', { name: 'Show content: klauvie' });
    await user.click(withContent as HTMLElement);
    expect(screen.getAllByText('Which storage should the cache use?').length).toBeGreaterThan(1);
    expect(screen.getByText('SQLite')).toBeInTheDocument();
    // The dismissed one is the only row of that project still collapsed; it has no saved text.
    await user.click(screen.getByRole('button', { name: 'Show content: klauvie' }));
    expect(
      screen.getByText('No question or permission text was saved for this note.'),
    ).toBeInTheDocument();
  });

  it('opens the detail panel for the notification’s session', async () => {
    const { user, onOpen } = await renderCenter();
    const [first] = screen.getAllByRole('button', { name: 'Open details: billing' });
    await user.click(first as HTMLElement);
    expect(onOpen).toHaveBeenCalledWith(
      { provider: 'codex', sessionId: allowed.notification.sessionId },
      'notifications',
    );
  });
});

describe('tabs and search', () => {
  it('sends the tab as a status filter and resets the window', async () => {
    const { user, state } = await renderCenter();
    await user.click(screen.getByRole('radio', { name: /^Earlier/ }));
    await waitFor(() => expect(last(state.queries).filter.status).toBe('earlier'));
    expect(last(state.queries).limit).toBe(50);
  });

  it('debounces the search and sends it trimmed', async () => {
    const { user, state } = await renderCenter();
    const before = state.queries.length;
    await user.type(screen.getByRole('searchbox', { name: 'Search notifications' }), '  klau ');
    expect(state.queries).toHaveLength(before);
    await waitFor(() => expect(last(state.queries).filter.search).toBe('klau'));
    expect(state.queries.length).toBe(before + 1);
  });

  it('has no provider, project, type or date filters and never narrows by them', async () => {
    const { state } = await renderCenter();
    for (const name of [/^Provider/, /^Project/, /^Type/, /^Date/, /^Whole-history/]) {
      expect(screen.queryByRole('button', { name })).toBeNull();
    }
    const { filter } = last(state.queries);
    expect([filter.provider, filter.project, filter.kind, filter.since, filter.until]).toEqual([
      'all',
      null,
      null,
      null,
      null,
    ]);
  });
});

describe('empty states', () => {
  it('speaks as Vie when nothing is new', async () => {
    backend(centerView({ items: [], total: 0, counts: { unread: 0, read: 0, dismissed: 0 } }));
    render(
      <ToastProvider>
        <Notifications
          revision="1"
          now={NOW}
          selectedKey={null}
          onOpen={vi.fn()}
          onChanged={vi.fn()}
        />
      </ToastProvider>,
    );
    expect(await screen.findByText('All caught up, Boss.')).toBeInTheDocument();
    expect(screen.getByText(/under Earlier/)).toBeInTheDocument();
  });

  it('says nothing matches and offers to clear the search', async () => {
    const state = backend();
    const { user } = await renderCenter(state);
    state.view = centerView({ items: [], total: 0 });
    await user.type(screen.getByRole('searchbox', { name: 'Search notifications' }), 'zzz');
    expect(await screen.findByText('Nothing matches that.')).toBeInTheDocument();
    const [, inEmpty] = screen.getAllByRole('button', { name: 'Clear search' });
    await user.click(inEmpty as HTMLElement);
    await waitFor(() => expect(last(state.queries).filter.search).toBeNull());
    expect(screen.getByRole('searchbox', { name: 'Search notifications' })).toHaveValue('');
  });

  it('has its own words for an empty Earlier tab', async () => {
    const state = backend();
    const { user } = await renderCenter(state);
    state.view = centerView({ items: [], total: 0 });
    await user.click(screen.getByRole('radio', { name: /^Earlier/ }));
    expect(await screen.findByText('Nothing earlier yet.')).toBeInTheDocument();
  });
});

describe('row actions', () => {
  it('marks one notification read without a dialog and tells the shell', async () => {
    const state = backend();
    const { user, onChanged } = await renderCenter(state);
    await user.click(screen.getByRole('button', { name: 'Mark as read: klauvie' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    expect(state.changes[0]).toEqual({
      action: 'markRead',
      target: { kind: 'receipts', receipts: [asked.notification.receipt] },
    });
    expect(await screen.findByText('1 notification marked as read')).toBeInTheDocument();
    expect(onChanged).toHaveBeenCalled();
    // The list was read again afterwards.
    expect(state.queries.length).toBeGreaterThan(1);
  });

  it('offers mark-unread only for a read notification and no actions but delete once dismissed', async () => {
    await renderCenter();
    expect(screen.getByRole('button', { name: 'Mark as unread: billing' })).toBeInTheDocument();
    const dismissedRow = screen
      .getAllByRole('listitem')
      .find((row) => within(row).queryByText('Dismissed')) as HTMLElement;
    expect(within(dismissedRow).queryByRole('button', { name: /^Dismiss:/ })).toBeNull();
    expect(within(dismissedRow).queryByRole('button', { name: /^Mark as/ })).toBeNull();
    expect(within(dismissedRow).getByRole('button', { name: /^Delete:/ })).toBeInTheDocument();
  });

  it('asks before deleting, names the count, and does nothing on cancel', async () => {
    const state = backend();
    const { user } = await renderCenter(state);
    await user.click(screen.getAllByRole('button', { name: 'Delete: klauvie' })[0] as HTMLElement);
    const dialog = await screen.findByRole('alertdialog', { name: 'Delete 1 notification?' });
    expect(within(dialog).getByText(/can’t be undone|can't be undone/)).toBeInTheDocument();
    expect(within(dialog).getByRole('button', { name: 'Cancel' })).toHaveFocus();
    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(state.changes).toHaveLength(0);
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  });

  it('deletes after confirmation', async () => {
    const state = backend();
    const { user } = await renderCenter(state);
    await user.click(screen.getByRole('button', { name: 'Delete: billing' }));
    await user.click(await screen.findByRole('button', { name: 'Delete permanently' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    expect(state.changes[0]).toEqual({
      action: 'delete',
      target: { kind: 'receipts', receipts: [allowed.notification.receipt] },
    });
    expect(await screen.findByText('1 notification deleted')).toBeInTheDocument();
  });
});

describe('selection and bulk changes', () => {
  it('selects several rows and applies the action to exactly those receipts', async () => {
    const state = backend();
    state.outcome = { affected: 2, complete: true };
    const { user } = await renderCenter(state);
    const [a, b] = rowBoxes();
    await user.click(a as HTMLElement);
    await user.click(b as HTMLElement);
    const bar = screen.getByRole('region', { name: 'Actions for the selection' });
    expect(within(bar).getByText('2 selected')).toBeInTheDocument();
    expect(within(bar).queryByRole('button', { name: 'Dismiss' })).toBeNull();
    await user.click(within(bar).getByRole('button', { name: 'Mark as read' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    expect(state.changes[0]).toEqual({
      action: 'markRead',
      target: {
        kind: 'receipts',
        receipts: [allowed.notification.receipt, asked.notification.receipt],
      },
    });
    expect(await screen.findByText('2 notifications marked as read')).toBeInTheDocument();
    // The selection is cleared afterwards.
    expect(screen.queryByRole('region', { name: 'Actions for the selection' })).toBeNull();
  });

  it('confirms a bulk delete with the exact count and the scope sentence', async () => {
    const state = backend();
    const { user } = await renderCenter(state);
    await user.click(screen.getByRole('checkbox', { name: 'Select all shown' }));
    const bar = screen.getByRole('region', { name: 'Actions for the selection' });
    expect(within(bar).getByText('3 selected')).toBeInTheDocument();
    await user.click(within(bar).getByRole('button', { name: 'Delete' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Delete 3 notifications?' });
    expect(
      within(dialog).getByText('Applies to exactly the notifications you selected.'),
    ).toBeInTheDocument();
    expect(state.changes).toHaveLength(0);
  });

  it('offers "select all that match" and then changes by filter, bounded by `through`', async () => {
    const state = backend(centerView({ more: true, total: 120 }));
    state.outcome = { affected: 120, complete: true };
    const { user } = await renderCenter(state);
    await user.click(screen.getByRole('checkbox', { name: 'Select all shown' }));
    await user.click(screen.getByRole('button', { name: 'Select all 120 that match' }));
    expect(screen.getByText('120 selected')).toBeInTheDocument();
    expect(screen.getByText(/including those not shown/)).toBeInTheDocument();
    await user.click(
      within(screen.getByRole('region', { name: 'Actions for the selection' })).getByRole(
        'button',
        {
          name: 'Delete',
        },
      ),
    );
    const dialog = await screen.findByRole('alertdialog', { name: 'Delete 120 notifications?' });
    expect(within(dialog).getByText(/matching the current tab and search/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole('button', { name: 'Delete permanently' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    const change = state.changes[0] as NotificationChange;
    expect(change.action).toBe('delete');
    expect(change.target).toMatchObject({ kind: 'matching', through: '900' });
    expect((change.target as { filter: { status: string } }).filter.status).toBe('unread');
  });

  it('even a non-destructive change that reaches past the selection asks first', async () => {
    const state = backend(centerView({ more: true, total: 120 }));
    const { user } = await renderCenter(state);
    await user.click(screen.getByRole('checkbox', { name: 'Select all shown' }));
    await user.click(screen.getByRole('button', { name: 'Select all 120 that match' }));
    await user.click(
      within(screen.getByRole('region', { name: 'Actions for the selection' })).getByRole(
        'button',
        {
          name: 'Mark as read',
        },
      ),
    );
    await screen.findByRole('alertdialog', { name: 'Mark 120 notifications as read?' });
    expect(state.changes).toHaveLength(0);
  });

  it('drops the matching selection when the tab changes', async () => {
    const state = backend(centerView({ more: true, total: 120 }));
    const { user } = await renderCenter(state);
    await user.click(screen.getByRole('checkbox', { name: 'Select all shown' }));
    await user.click(screen.getByRole('button', { name: 'Select all 120 that match' }));
    await user.click(screen.getByRole('radio', { name: /^Earlier/ }));
    await waitFor(() => expect(screen.queryByText(/including those not shown/)).toBeNull());
  });

  it('offers mark-unread instead of mark-read on the Earlier tab', async () => {
    const { user } = await renderCenter();
    await user.click(screen.getByRole('radio', { name: /^Earlier/ }));
    await user.click(screen.getByRole('checkbox', { name: 'Select all shown' }));
    const bar = screen.getByRole('region', { name: 'Actions for the selection' });
    expect(within(bar).getByRole('button', { name: 'Mark as unread' })).toBeInTheDocument();
    expect(within(bar).getByRole('button', { name: 'Delete' })).toBeInTheDocument();
    expect(within(bar).queryByRole('button', { name: 'Mark as read' })).toBeNull();
    expect(within(bar).queryByRole('button', { name: 'Dismiss' })).toBeNull();
  });

  it('reports a partial run honestly and nothing-to-do as such', async () => {
    const state = backend();
    state.outcome = { affected: 0, complete: true };
    const { user } = await renderCenter(state);
    await user.click(screen.getByRole('button', { name: 'Mark as read: klauvie' }));
    expect(await screen.findByText('Nothing needed changing.')).toBeInTheDocument();
    state.outcome = { affected: 500, complete: false };
    await user.click(screen.getByRole('button', { name: 'Mark as read: klauvie' }));
    expect(await screen.findByText(/Changed 500 so far/)).toBeInTheDocument();
  });
});

describe('mark all as read and clear history', () => {
  const HISTORY = {
    status: 'earlier',
    provider: 'all',
    project: null,
    kind: null,
    since: null,
    until: null,
    search: null,
  };

  it('clears every earlier notification after a confirmation, whatever was searched', async () => {
    const state = backend(centerView({ totals: { unread: 4, read: 6, dismissed: 2 } }));
    state.outcome = { affected: 8, complete: true };
    const { user } = await renderCenter(state);
    await user.type(screen.getByRole('searchbox', { name: 'Search notifications' }), 'klau');
    await waitFor(() => expect(last(state.queries).filter.search).toBe('klau'));
    await user.click(screen.getByRole('button', { name: 'Clear history' }));
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Clear all 8 earlier notifications?',
    });
    expect(
      within(dialog).getByText(/not only the ones that match your search/),
    ).toBeInTheDocument();
    expect(within(dialog).getByText(/can’t be undone|can't be undone/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole('button', { name: 'Clear history' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    expect(state.changes[0]).toEqual({
      action: 'delete',
      target: { kind: 'matching', filter: HISTORY, through: '900' },
    });
    expect(await screen.findByText('8 notifications deleted')).toBeInTheDocument();
  });

  it('marks every unread notification as read after a confirmation', async () => {
    const state = backend(centerView({ totals: { unread: 4, read: 6, dismissed: 2 } }));
    const { user } = await renderCenter(state);
    await user.click(screen.getByRole('button', { name: 'Mark all as read' }));
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Mark all 4 unread notifications as read?',
    });
    expect(within(dialog).getByRole('button', { name: 'Cancel' })).toHaveFocus();
    await user.click(within(dialog).getByRole('button', { name: 'Mark all as read' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    expect(state.changes[0]).toEqual({
      action: 'markRead',
      target: { kind: 'matching', filter: { ...HISTORY, status: 'unread' }, through: '900' },
    });
  });

  it('cannot be used when there is nothing to change', async () => {
    const state = backend(centerView({ totals: { unread: 0, read: 0, dismissed: 0 } }));
    const { user } = await renderCenter(state);
    const markAll = screen.getByRole('button', { name: 'Mark all as read' });
    const clear = screen.getByRole('button', { name: 'Clear history' });
    expect(markAll).toHaveAttribute('aria-disabled', 'true');
    expect(clear).toHaveAttribute('aria-disabled', 'true');
    await user.click(markAll);
    await user.click(clear);
    expect(state.changes).toHaveLength(0);
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });
});

describe('language, failures and accessibility', () => {
  it('is written in Turkish too, with Turkish plural-safe counts', async () => {
    setLanguagePreference('tr');
    backend();
    render(
      <ToastProvider>
        <Notifications
          revision="1"
          now={NOW}
          selectedKey={null}
          onOpen={vi.fn()}
          onChanged={vi.fn()}
        />
      </ToastProvider>,
    );
    expect(await screen.findByRole('list', { name: 'Bugün' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: 'Yeni, 1 bildirim' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: 'Geçmiş, 2 bildirim' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Tümünü okundu işaretle' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Geçmişi temizle' })).toBeInTheDocument();
    expect(screen.getByRole('searchbox', { name: 'Bildirimlerde ara' })).toBeInTheDocument();
  });

  it('keeps the page usable and offers a retry when the first read fails', async () => {
    invoke.mockRejectedValueOnce({ kind: 'internal' });
    invoke.mockResolvedValue(centerView());
    const props = { onOpen: vi.fn(), onChanged: vi.fn() };
    render(
      <ToastProvider>
        <Notifications revision="1" now={NOW} selectedKey={null} {...props} />
      </ToastProvider>,
    );
    const user = userEvent.setup();
    expect(await screen.findByText(/couldn't be loaded/)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('list', { name: 'Today' })).toBeInTheDocument();
  });

  it('reloads when the dashboard revision moves', async () => {
    const state = backend();
    const props = { onOpen: vi.fn(), onChanged: vi.fn() };
    const { rerender } = render(
      <ToastProvider>
        <Notifications revision="1" now={NOW} selectedKey={null} {...props} />
      </ToastProvider>,
    );
    await screen.findByRole('list', { name: 'Today' });
    const before = state.queries.length;
    await act(async () => {
      rerender(
        <ToastProvider>
          <Notifications revision="2" now={NOW} selectedKey={null} {...props} />
        </ToastProvider>,
      );
    });
    await waitFor(() => expect(state.queries.length).toBe(before + 1));
  });

  it('has no axe violations, with the bulk bar and the dialog open', async () => {
    const { container, user } = await renderCenter();
    await expectNoAxeViolations(container);
    await user.click(screen.getByRole('checkbox', { name: 'Select all shown' }));
    await expectNoAxeViolations(container);
    await user.click(
      within(screen.getByRole('region', { name: 'Actions for the selection' })).getByRole(
        'button',
        {
          name: 'Delete',
        },
      ),
    );
    await screen.findByRole('alertdialog');
    await expectNoAxeViolations(document.body);
  });
});

describe('Notifications: bringing a popup notification forward', () => {
  function withFocus(focus: { receipt: string; count: number } | null) {
    return (
      <ToastProvider>
        <Notifications
          revision="1"
          now={NOW}
          selectedKey={null}
          onOpen={vi.fn()}
          onChanged={vi.fn()}
          focus={focus}
        />
      </ToastProvider>
    );
  }

  const rowOf = (receipt: string) =>
    document.querySelector<HTMLElement>(`li[data-receipt="${receipt}"]`);

  it('clears the search, looks under Earlier (opening the popup read it), then opens and marks the row', async () => {
    const state = backend();
    const { rerender } = render(withFocus(null));
    const user = userEvent.setup();
    await screen.findByRole('list', { name: 'Today' });
    await user.type(screen.getByRole('searchbox', { name: 'Search notifications' }), 'x');
    await waitFor(() => expect(last(state.queries).filter.search).toBe('x'));
    const before = state.queries.length;

    const receipt = asked.notification.receipt;
    rerender(withFocus({ receipt, count: 1 }));

    await waitFor(() =>
      expect(last(state.queries).filter).toMatchObject({ status: 'earlier', search: null }),
    );
    expect(screen.getByRole('searchbox', { name: 'Search notifications' })).toHaveValue('');
    expect(state.queries.length).toBeGreaterThan(before);
    await waitFor(() => expect(rowOf(receipt)).toHaveClass('crow-flash'));
    expect(
      within(rowOf(receipt) as HTMLElement).getByRole('button', { name: /^Hide content/ }),
    ).toHaveAttribute('aria-expanded', 'true');
    // Navigation only: the backend marked it read when the popup opened; nothing else changes.
    expect(state.changes).toEqual([]);
  });

  it('falls back to New when the read mark was not saved', async () => {
    const state = backend();
    const receipt = asked.notification.receipt;
    invoke.mockImplementation((command: string, args: Record<string, unknown>) => {
      if (command !== 'notification_center') return Promise.reject(new Error(command));
      const query = args.query as CenterQuery;
      state.queries.push(query);
      const items = ROWS.filter((row) =>
        query.filter.status === 'earlier'
          ? row.notification.receipt !== receipt
          : row.notification.receipt === receipt,
      );
      return Promise.resolve(centerView({ items, total: items.length, canGrow: false }));
    });
    const { rerender } = render(withFocus(null));
    await screen.findByRole('list', { name: 'Today' });
    rerender(withFocus({ receipt, count: 1 }));
    await waitFor(() => expect(rowOf(receipt)).toHaveClass('crow-flash'));
    expect(last(state.queries).filter.status).toBe('unread');
    expect(screen.queryByText('That notification is no longer in the list.')).toBeNull();
  });

  it('can be asked for the same notification again', async () => {
    const state = backend();
    const { rerender } = render(withFocus(null));
    await screen.findByRole('list', { name: 'Today' });
    const receipt = asked.notification.receipt;
    rerender(withFocus({ receipt, count: 1 }));
    await waitFor(() => expect(rowOf(receipt)).toHaveClass('crow-flash'));
    const reads = state.queries.length;
    rerender(withFocus({ receipt, count: 2 }));
    await waitFor(() => expect(state.queries.length).toBeGreaterThan(reads));
  });

  it('says so when the notification is not in the history any more', async () => {
    backend(centerView({ canGrow: false }));
    const { rerender } = render(withFocus(null));
    await screen.findByRole('list', { name: 'Today' });
    rerender(withFocus({ receipt: '999999', count: 1 }));
    expect(await screen.findByText('That notification is no longer in the list.')).toBeVisible();
  });

  it('loads further windows while the notification may still be below', async () => {
    const state = backend(centerView({ more: true, canGrow: true }));
    const { rerender } = render(withFocus(null));
    await screen.findByRole('list', { name: 'Today' });
    rerender(withFocus({ receipt: '999999', count: 1 }));
    await waitFor(() => expect(Math.max(...state.queries.map((q) => q.limit))).toBeGreaterThan(50));
    // It stops after a few windows on each of the two tabs instead of paging forever.
    expect(await screen.findByText('That notification is no longer in the list.')).toBeVisible();
    expect(state.queries.map((query) => query.filter.status)).toContain('unread');
    expect(state.queries.length).toBeLessThanOrEqual(13);
  });
});

describe('Go to session from a notification', () => {
  // Two sessions of the same project and one of the other provider, new, read and dismissed.
  const first = entry('klauvie', { receipt: '31', sessionId: 'one' });
  const second = entry('klauvie', { receipt: '32', sessionId: 'two', readAt: NOW - MINUTE });
  const codex = entry('klauvie', {
    receipt: '33',
    provider: 'codex',
    sessionId: 'one',
    dismissedAt: NOW - MINUTE,
  });
  const list = () => backend(centerView({ items: [first, second, codex] }));
  const go = (index: number) =>
    screen.getAllByRole('button', { name: 'Go to session: klauvie' })[index] as HTMLElement;

  it('is on every row, and goes to the exact session of that row, never by project', async () => {
    const { state, user } = await renderCenter(list());
    for (const index of [0, 1, 2]) {
      expect(go(index)).toHaveTextContent('Go to session');
      await user.click(go(index));
      await waitFor(() => expect(go(index)).not.toHaveAttribute('aria-disabled'));
    }
    expect(state.opened).toEqual([
      { provider: 'claude', sessionId: 'one' },
      { provider: 'claude', sessionId: 'two' },
      { provider: 'codex', sessionId: 'one' },
    ]);
  });

  it('marks only an unread note read, and only after its session was shown', async () => {
    const { state, user, onChanged } = await renderCenter(list());
    let shown: (value: null) => void = () => {};
    state.openSession = () => new Promise((resolve) => (shown = resolve));
    await user.click(go(0));
    expect(screen.getByText('Looking for the chat in VS Code…')).toBeInTheDocument();
    // One at a time: the other rows wait.
    await user.click(go(1));
    expect(state.opened).toHaveLength(1);
    expect(state.changes).toEqual([]);
    await act(async () => shown(null));
    expect(state.changes).toEqual([
      { action: 'markRead', target: { kind: 'receipts', receipts: ['31'] } },
    ]);
    expect(onChanged).toHaveBeenCalledTimes(1);
    // A read and a dismissed note change nothing.
    state.openSession = () => Promise.resolve(null);
    await user.click(go(1));
    await user.click(go(2));
    expect(state.changes).toHaveLength(1);
  });

  it.each([
    [{ kind: 'session', reason: 'noBridge' }, /No open VS Code window has Klauvie's extension/],
    [{ kind: 'session', reason: 'noWindow' }, /isn't open in VS Code/],
    [{ kind: 'session', reason: 'ambiguous' }, /Nothing was opened, to avoid the wrong chat/],
    [{ kind: 'session', reason: 'notFound' }, /no longer in the provider's history/],
    [{ kind: 'session', reason: 'notRunning' }, /isn't open right now/],
    [{ kind: 'session', reason: 'elsewhere' }, /runs in a terminal/],
    [{ kind: 'invalidInput', field: 'session' }, /no longer valid/],
    [{ kind: 'timeout' }, /No response in time/],
  ])('says why in the row when the answer is %j, and marks nothing', async (error, text) => {
    const { state, user, container, onChanged } = await renderCenter(list());
    state.openSession = () => Promise.reject(error);
    await user.click(go(0));
    const row = go(0).closest('li') as HTMLElement;
    expect(await within(row).findByRole('alert')).toHaveTextContent(text);
    expect(screen.getAllByRole('alert')).toHaveLength(1);
    expect(state.changes).toEqual([]);
    expect(onChanged).not.toHaveBeenCalled();
    await expectNoAxeViolations(container);
    // The next try, on any row, clears the reason.
    state.openSession = () => Promise.resolve(null);
    await user.click(go(1));
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('keeps the selection and the open rows', async () => {
    const { user } = await renderCenter(list());
    await user.click(rowBoxes()[1] as HTMLElement);
    await user.click(screen.getAllByRole('button', { name: /^Show content/ })[2] as HTMLElement);
    await user.click(go(0));
    expect(rowBoxes()[1]).toBeChecked();
    expect(screen.getAllByRole('button', { name: /^Hide content/ })).toHaveLength(1);
  });
});
