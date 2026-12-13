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
}

function backend(view: CenterView = centerView()): Backend {
  const state: Backend = {
    view,
    queries: [],
    changes: [],
    outcome: { affected: 1, complete: true },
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

  it('puts the state counts on the tabs', async () => {
    await renderCenter();
    expect(screen.getByRole('radio', { name: 'All, 3 notifications' })).toBeChecked();
    expect(screen.getByRole('radio', { name: 'Unread, 1 notification' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: 'Dismissed, 1 notification' })).toBeInTheDocument();
  });

  it('asks the backend for a first window only, never the whole history', async () => {
    const { state } = await renderCenter();
    expect(state.queries[0]?.limit).toBe(50);
    expect(state.queries[0]?.filter.status).toBe('all');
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

describe('filters', () => {
  it('sends the tab as a status filter and resets the window', async () => {
    const { user, state } = await renderCenter();
    await user.click(screen.getByRole('radio', { name: /^Unread/ }));
    await waitFor(() => expect(last(state.queries).filter.status).toBe('unread'));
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

  it('sends provider, project, type and date filters, and clears them in one step', async () => {
    const { user, state } = await renderCenter();
    await user.click(screen.getByRole('button', { name: /^Provider/ }));
    await user.click(await screen.findByRole('option', { name: 'Codex' }));
    await waitFor(() => expect(last(state.queries).filter.provider).toBe('codex'));

    await user.click(screen.getByRole('button', { name: /^Project/ }));
    await user.click(await screen.findByRole('option', { name: /billing/ }));
    await waitFor(() => expect(last(state.queries).filter.project).toBe('billing'));

    await user.click(screen.getByRole('button', { name: /^Type/ }));
    await user.click(await screen.findByRole('option', { name: 'Question' }));
    await waitFor(() => expect(last(state.queries).filter.kind).toBe('question'));

    await user.click(screen.getByRole('button', { name: /^Date/ }));
    await user.click(await screen.findByRole('option', { name: 'Today' }));
    await waitFor(() => expect(last(state.queries).filter.since).not.toBeNull());

    await user.click(screen.getByRole('button', { name: 'Clear filters' }));
    await waitFor(() => {
      const { filter } = last(state.queries);
      expect([filter.provider, filter.project, filter.kind, filter.since]).toEqual([
        'all',
        null,
        null,
        null,
      ]);
    });
  });
});

describe('empty states', () => {
  it('speaks as Vie on an empty history', async () => {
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
    expect(await screen.findByText('No notes yet, Boss.')).toBeInTheDocument();
  });

  it('says nothing matches and offers to clear when filters empty the list', async () => {
    const state = backend();
    const { user } = await renderCenter(state);
    state.view = centerView({ items: [], total: 0 });
    await user.click(screen.getByRole('radio', { name: /^Read/ }));
    await user.click(screen.getByRole('button', { name: /^Provider/ }));
    await user.click(await screen.findByRole('option', { name: 'Codex' }));
    expect(await screen.findByText('Nothing matches that.')).toBeInTheDocument();
    expect(screen.getAllByRole('button', { name: 'Clear filters' }).length).toBeGreaterThan(0);
  });

  it('has its own words for an empty Unread tab', async () => {
    const state = backend();
    const { user } = await renderCenter(state);
    state.view = centerView({ items: [], total: 0 });
    await user.click(screen.getByRole('radio', { name: /^Unread/ }));
    expect(await screen.findByText('All caught up, Boss.')).toBeInTheDocument();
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
    await user.click(within(bar).getByRole('button', { name: 'Dismiss' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    expect(state.changes[0]).toEqual({
      action: 'dismiss',
      target: {
        kind: 'receipts',
        receipts: [allowed.notification.receipt, asked.notification.receipt],
      },
    });
    expect(await screen.findByText('2 notifications dismissed')).toBeInTheDocument();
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
    expect(within(dialog).getByText(/matching the current tab and filters/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole('button', { name: 'Delete permanently' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    const change = state.changes[0] as NotificationChange;
    expect(change.action).toBe('delete');
    expect(change.target).toMatchObject({ kind: 'matching', through: '900' });
    expect((change.target as { filter: { status: string } }).filter.status).toBe('all');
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

  it('drops the matching selection when a filter changes', async () => {
    const state = backend(centerView({ more: true, total: 120 }));
    const { user } = await renderCenter(state);
    await user.click(screen.getByRole('checkbox', { name: 'Select all shown' }));
    await user.click(screen.getByRole('button', { name: 'Select all 120 that match' }));
    await user.click(screen.getByRole('radio', { name: /^Unread/ }));
    await waitFor(() => expect(screen.queryByText(/including those not shown/)).toBeNull());
  });

  it('hides read and dismiss actions on the Dismissed tab', async () => {
    const { user } = await renderCenter();
    await user.click(screen.getByRole('radio', { name: /^Dismissed/ }));
    await user.click(screen.getByRole('checkbox', { name: 'Select all shown' }));
    const bar = screen.getByRole('region', { name: 'Actions for the selection' });
    expect(within(bar).getByRole('button', { name: 'Delete' })).toBeInTheDocument();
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

describe('whole-history actions', () => {
  async function choose(user: ReturnType<typeof userEvent.setup>, name: RegExp) {
    await user.click(screen.getByRole('button', { name: 'Whole-history actions' }));
    await user.click(await screen.findByRole('menuitem', { name }));
  }

  it('says the action covers the whole history and uses the stored totals', async () => {
    const state = backend(centerView({ totals: { unread: 4, read: 6, dismissed: 2 } }));
    state.outcome = { affected: 12, complete: true };
    const { user } = await renderCenter(state);
    await choose(user, /Clear all notifications/);
    const dialog = await screen.findByRole('alertdialog', { name: 'Clear all 12 notifications?' });
    expect(
      within(dialog).getByText('Applies to the whole history, whatever the tab and filters show.'),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole('button', { name: 'Clear all' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    expect(state.changes[0]).toEqual({
      action: 'delete',
      target: {
        kind: 'matching',
        filter: {
          status: 'all',
          provider: 'all',
          project: null,
          kind: null,
          since: null,
          until: null,
          search: null,
        },
        through: '900',
      },
    });
  });

  it('clears read notifications and notes that dismissed ones are excluded', async () => {
    const state = backend(centerView({ totals: { unread: 4, read: 6, dismissed: 2 } }));
    const { user } = await renderCenter(state);
    await choose(user, /Clear read notifications/);
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Clear all 6 read notifications?',
    });
    expect(within(dialog).getByText(/also dismissed are not included/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole('button', { name: 'Clear read' }));
    await waitFor(() =>
      expect(state.changes[0]?.target).toMatchObject({ filter: { status: 'read' } }),
    );
  });

  it('marks every unread notification as read, ignoring the filters on screen', async () => {
    const state = backend(centerView({ totals: { unread: 4, read: 6, dismissed: 2 } }));
    const { user } = await renderCenter(state);
    await choose(user, /Mark all unread as read/);
    await user.click(await screen.findByRole('button', { name: 'Mark all as read' }));
    await waitFor(() => expect(state.changes).toHaveLength(1));
    expect(state.changes[0]?.action).toBe('markRead');
    expect(state.changes[0]?.target).toMatchObject({
      kind: 'matching',
      filter: { status: 'unread' },
    });
  });

  it('does nothing and says so when there is nothing to change', async () => {
    const state = backend(centerView({ totals: { unread: 0, read: 6, dismissed: 2 } }));
    const { user } = await renderCenter(state);
    await choose(user, /Mark all unread as read/);
    expect(await screen.findByText('Nothing needed changing.')).toBeInTheDocument();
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
    expect(screen.getByRole('radio', { name: 'Okunmamış, 1 bildirim' })).toBeInTheDocument();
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

  it('resets the filters, reads fresh data, then opens and marks the row', async () => {
    const state = backend();
    const { rerender } = render(withFocus(null));
    const user = userEvent.setup();
    await screen.findByRole('list', { name: 'Today' });
    await user.click(screen.getByRole('radio', { name: /^Dismissed/ }));
    await waitFor(() => expect(last(state.queries).filter.status).toBe('dismissed'));
    const before = state.queries.length;

    const receipt = asked.notification.receipt;
    rerender(withFocus({ receipt, count: 1 }));

    await waitFor(() => expect(last(state.queries).filter.status).toBe('all'));
    expect(state.queries.length).toBeGreaterThan(before);
    await waitFor(() => expect(rowOf(receipt)).toHaveClass('crow-flash'));
    expect(
      within(rowOf(receipt) as HTMLElement).getByRole('button', { name: /^Hide content/ }),
    ).toHaveAttribute('aria-expanded', 'true');
    // Navigation only: no change request, so nothing was marked read or dismissed.
    expect(state.changes).toEqual([]);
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
    // It stops after a few windows instead of paging forever.
    expect(await screen.findByText('That notification is no longer in the list.')).toBeVisible();
    expect(state.queries.length).toBeLessThanOrEqual(8);
  });
});
