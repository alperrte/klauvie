import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { ComponentProps } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { expectNoAxeViolations } from '../../test/axe';
import { MINUTE, NOW, counts, dashboard, session } from '../../test/factories';
import { ToastProvider } from '../ui';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const { History } = await import('./History');

const ended = session({
  sessionId: 's-end',
  projectName: 'klauvie',
  lifecycle: 'ended',
  lastSeenAt: NOW - 5 * MINUTE,
});
const earlier = session({
  provider: 'codex',
  sessionId: 's-old',
  projectName: 'notlar-api',
  projectKey: 'c:\\work\\notlar-api',
  state: { kind: 'unknown' },
  freshness: 'lastKnown',
  number: 2,
  name: 'Ödeme akışı',
  lastSeenAt: NOW - 60 * MINUTE,
});
// Still open: lives on the Sessions screen, never in the history.
const open = session({ sessionId: 's-open', projectName: 'acik', state: { kind: 'unknown' } });

function withHistory(sessions = [ended, earlier, open]) {
  return dashboard({ sections: { other: sessions }, sessionCounts: counts(sessions) });
}

function renderHistory(props: Partial<ComponentProps<typeof History>> = {}) {
  const handlers = { onOpen: vi.fn(), onShowMore: vi.fn() };
  const result = render(
    <ToastProvider>
      <History view={withHistory()} now={NOW} selectedKey={null} {...handlers} {...props} />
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

describe('History', () => {
  it('groups finished and earlier sessions by project, newest first, without open ones', async () => {
    const { container } = renderHistory();
    expect(groupTitles()).toEqual(['klauvie', 'notlar-api']);
    expect(screen.queryByRole('article', { name: 'acik' })).toBeNull();
    await expectNoAxeViolations(container);
  });

  it('searches project, session name and provider in the selected language', async () => {
    const user = userEvent.setup();
    renderHistory();
    const search = screen.getByRole('searchbox', { name: 'Geçmiş oturumlarda ara' });
    await user.type(search, 'ÖDEME');
    expect(groupTitles()).toEqual(['notlar-api']);
    await user.clear(search);
    await user.type(search, 'codex');
    expect(groupTitles()).toEqual(['notlar-api']);
    await user.clear(search);
    await user.type(search, 'yok-böyle');
    expect(screen.getByText('Aramayla eşleşen oturum yok.')).toBeVisible();
    await user.click(screen.getAllByRole('button', { name: 'Aramayı temizle' })[0]!);
    expect(search).toHaveValue('');
    expect(groupTitles()).toEqual(['klauvie', 'notlar-api']);
  });

  it('deletes one session only after a confirmation', async () => {
    const user = userEvent.setup();
    renderHistory();
    await user.click(screen.getByRole('button', { name: 'klauvie için seçenekler' }));
    expect(screen.queryByRole('menuitem', { name: 'Oturumu temizle' })).toBeNull();
    await user.click(screen.getByRole('menuitem', { name: 'Geçmişten sil' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Oturum 1 silinsin mi?' });
    expect(within(dialog).getByRole('button', { name: 'Vazgeç' })).toHaveFocus();
    expect(invoke).not.toHaveBeenCalled();

    invoke.mockResolvedValueOnce({ affected: 1, complete: true });
    await user.click(within(dialog).getByRole('button', { name: 'Sil' }));
    expect(invoke).toHaveBeenCalledWith('forget_sessions', {
      target: { kind: 'session', session: { provider: 'claude', sessionId: 's-end' } },
    });
    expect(await screen.findByText('1 oturum silindi.')).toBeVisible();
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('clears the whole history after a confirmation and says when nothing went', async () => {
    const user = userEvent.setup();
    renderHistory();
    await user.click(screen.getByRole('button', { name: 'Geçmişi temizle' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Tüm geçmiş temizlensin mi?' });
    invoke.mockResolvedValueOnce({ affected: 0, complete: true });
    await user.click(within(dialog).getByRole('button', { name: 'Geçmişi temizle' }));
    expect(invoke).toHaveBeenCalledWith('forget_sessions', { target: { kind: 'history' } });
    // Not the sentence about one session that is still being watched: none was picked.
    expect(await screen.findByText('Silinecek biten oturum yok.')).toBeVisible();
  });

  it('reports an unfinished delete and keeps nothing on cancel', async () => {
    const user = userEvent.setup();
    renderHistory();
    await user.click(screen.getByRole('button', { name: 'Geçmişi temizle' }));
    await user.click(screen.getByRole('button', { name: 'Vazgeç' }));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(invoke).not.toHaveBeenCalled();

    await user.click(screen.getByRole('button', { name: 'Geçmişi temizle' }));
    invoke.mockResolvedValueOnce({ affected: 3, complete: false });
    await user.click(
      within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Geçmişi temizle' }),
    );
    expect(
      await screen.findByText('Bazı oturumlar hâlâ duruyor. Birazdan yeniden dene.'),
    ).toBeVisible();
  });

  it('shows an empty history and cannot clear it', () => {
    renderHistory({ view: withHistory([open]) });
    expect(screen.getByText('Geçmişte oturum yok.')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Geçmişi temizle' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );
  });

  it('asks for more finished sessions', async () => {
    const view = dashboard({
      sections: { other: { sessions: [ended], total: 40, more: true } },
      sessionCounts: counts([ended]),
    });
    const { onShowMore } = renderHistory({ view });
    await userEvent.click(screen.getByRole('button', { name: 'Daha fazla göster' }));
    expect(onShowMore).toHaveBeenCalledWith(['other']);
  });
});
