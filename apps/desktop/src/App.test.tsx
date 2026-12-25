import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { DashboardView, NotificationItem, PopupView, TrustView } from './api/types';
import { LANGUAGE_STORAGE_KEY, setLanguagePreference } from './i18n';
import { expectNoAxeViolations } from './test/axe';
import { counts, dashboard, health, notification, session } from './test/factories';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
vi.mock('@tauri-apps/api/event', () => ({
  listen: (name: string, handler: (event: { payload: unknown }) => void) => {
    const handlers = listeners.get(name) ?? new Set();
    listeners.set(name, handlers.add(handler));
    return Promise.resolve(() => handlers.delete(handler));
  },
}));

const { App } = await import('./App');
const { announcer } = await import('./vie/announcer');
const { VOICED_KEY } = await import('./vie/voice');

const waiting = session({ sessionId: 's-wait', projectName: 'klauvie' });
const EMPTY_TRUST: TrustView = {
  contractVersion: 2,
  records: [],
  candidates: [],
  unreadable: [],
  loadFailed: false,
  claudeLimits: 'off',
};

type Responses = Partial<Record<string, (args: unknown) => unknown>>;

/** Routes every command to a response; an unknown command fails the way the backend would. */
function backend(view: DashboardView, extra: Responses = {}) {
  const responses: Responses = {
    dashboard: () => view,
    panel_trust: () => EMPTY_TRUST,
    session_notifications: () => ({
      revision: view.revision,
      provider: 'claude',
      sessionId: 's-wait',
      session: waiting,
      active: [],
      activeTotal: 0,
      moreActive: false,
      dismissed: [],
      dismissedTotal: 0,
      moreDismissed: false,
    }),
    ...extra,
  };
  invoke.mockImplementation(async (command: string, args: unknown) => {
    const respond = responses[command];
    if (!respond) throw { kind: 'internal' };
    return respond(args);
  });
}

function populated(overrides: Partial<DashboardView> = {}) {
  return dashboard({
    sections: { waiting: [waiting] },
    sessionCounts: counts([waiting]),
    notifications: [notification({ sessionId: 's-wait' })],
    ...overrides,
  });
}

beforeEach(() => {
  invoke.mockReset();
});

describe('First setup', () => {
  const setup = (status: string, step = 'welcome') => ({
    status,
    step,
    skipped: [],
    newerAvailable: false,
  });

  it.each(['completed', 'skipped', 'notRequired'])(
    'goes straight to the Dashboard when %s',
    async (status) => {
      backend(populated(), { onboarding: () => setup(status) });
      const { container } = render(<App />);
      expect(await screen.findByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
      expect(container.querySelector('.app')).not.toHaveAttribute('data-arriving');
    },
  );

  it('goes to the Dashboard when the setup cannot be read', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    backend(populated(), {
      onboarding: () => {
        throw { kind: 'storage' };
      },
    });
    render(<App />);
    expect(await screen.findByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    expect(log.mock.calls).toEqual([['Klauvie could not read the first setup: storage']]);
    log.mockRestore();
  });

  it('continues an interrupted setup alone, and gives its place to the Dashboard', async () => {
    const user = userEvent.setup();
    backend(populated(), {
      onboarding: () => setup('interrupted', 'preferences'),
      change_onboarding: () => setup('skipped', 'preferences'),
    });
    const { container } = render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Kurulumu atla' }));
    expect(container.querySelector('.onb')).toBeNull();
    expect(await screen.findByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    expect(container.querySelector('.app')).toHaveAttribute('data-arriving', 'true');
  });

  it.each([
    { restarts: true, heard: [] },
    { restarts: false, heard: ['setup:welcome', 'setup:end'] },
  ])('lets Vie greet again only when the restart happened: $restarts', async (test) => {
    const user = userEvent.setup();
    window.localStorage.setItem(VOICED_KEY, JSON.stringify(['12', 'setup:welcome', 'setup:end']));
    let status = 'completed';
    backend(dashboard(), {
      onboarding: () => setup(status),
      change_onboarding: () => {
        if (!test.restarts) throw { kind: 'storage' };
        status = 'inProgress';
        return setup(status);
      },
    });
    render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Entegrasyonları kontrol et' }));
    await user.click(await screen.findByRole('button', { name: 'Kurulumu yeniden başlat' }));
    if (test.restarts) await screen.findByRole('heading', { name: 'Merhaba, ben Vie.' });
    else await screen.findByText('Yerel kayıt okunamadı ya da yazılamadı.');
    expect(JSON.parse(window.localStorage.getItem(VOICED_KEY)!)).toEqual(['12', ...test.heard]);
  });
});

describe('App shell', () => {
  it('shows a skeleton while the runtime starts, then the Dashboard', async () => {
    backend(populated({ health: health({ phase: 'starting' }) }));
    const { unmount } = render(<App />);
    expect(await screen.findByText('Oturumlar yükleniyor')).toBeInTheDocument();
    expect(screen.queryByRole('combobox')).toBeNull();
    unmount();

    backend(populated());
    const { container } = render(<App />);
    expect(await screen.findByRole('article', { name: 'klauvie' })).toBeVisible();
    expect(screen.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    expect(screen.getByText('İzleniyor')).toBeVisible();
    const nav = screen.getByRole('navigation', { name: 'Ana gezinme' });
    expect(
      within(nav).getByRole('button', { name: /Oturumlar, 1 oturum seni bekliyor/ }),
    ).toHaveAttribute('aria-current', 'page');
    await expectNoAxeViolations(container);
  });

  it('opens the detail panel from a desk note, reads the note, and closes when leaving the screen', async () => {
    const user = userEvent.setup();
    const view = populated();
    const note = view.notifications[0] as NotificationItem;
    backend(view, {
      session_notifications: () => ({
        revision: view.revision,
        provider: 'claude',
        sessionId: 's-wait',
        session: waiting,
        active: [note],
        activeTotal: 1,
        moreActive: false,
        dismissed: [],
        dismissedTotal: 0,
        moreDismissed: false,
      }),
      change_notifications: () => ({ affected: 1, complete: true }),
    });
    render(<App />);
    await user.click(await screen.findByRole('button', { name: /^klauvie .*Ayrıntıyı aç$/ }));
    expect(await screen.findByRole('complementary', { name: 'klauvie' })).toBeVisible();
    expect(invoke).toHaveBeenCalledWith('session_notifications', {
      session: { provider: 'claude', sessionId: 's-wait' },
    });
    // Opening is reading: the note is marked read, never answered or dismissed.
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith('change_notifications', {
        change: { action: 'markRead', target: { kind: 'receipts', receipts: [note.receipt] } },
      }),
    );
    expect(invoke.mock.calls.map((call) => call[0])).not.toContain('dismiss');

    await user.click(screen.getByRole('button', { name: 'Ayarlar' }));
    await user.click(screen.getByRole('button', { name: 'Entegrasyonlar' }));
    expect(screen.queryByRole('complementary')).toBeNull();
    expect(screen.getByRole('heading', { level: 1, name: 'Ayarlar' })).toBeVisible();
    expect(screen.getByRole('heading', { level: 2, name: 'Entegrasyonlar' })).toBeVisible();
    expect(await screen.findByRole('heading', { name: 'Claude Code' })).toBeVisible();
  });

  it('moves finished sessions to the history screen in the sidebar', async () => {
    const user = userEvent.setup();
    const ended = session({
      sessionId: 's-end',
      projectName: 'eski-proje',
      projectKey: 'c:\\work\\eski-proje',
      lifecycle: 'ended',
    });
    backend(
      dashboard({
        sections: { waiting: [waiting], other: [ended] },
        sessionCounts: counts([waiting, ended]),
      }),
    );
    render(<App />);
    expect(await screen.findByRole('article', { name: 'klauvie' })).toBeVisible();
    expect(screen.queryByRole('article', { name: 'eski-proje' })).toBeNull();

    const nav = screen.getByRole('navigation', { name: 'Ana gezinme' });
    await user.click(within(nav).getByRole('button', { name: 'Geçmiş oturumlar' }));
    expect(screen.getByRole('heading', { level: 1, name: 'Geçmiş oturumlar' })).toBeVisible();
    expect(screen.getByRole('article', { name: 'eski-proje' })).toBeVisible();
    expect(screen.queryByRole('article', { name: 'klauvie' })).toBeNull();
  });

  it('hides the pending summary once acknowledged and restores it on failure', async () => {
    const user = userEvent.setup();
    let fail = true;
    const twoUnread = [
      {
        provider: 'claude' as const,
        kind: { kind: 'readyToReview' as const },
        priority: 'p2' as const,
        read: false,
        dismissed: false,
        count: 2,
      },
    ];
    backend(populated({ pendingSummary: { count: 2 }, notificationCounts: twoUnread }), {
      acknowledge_pending_summary: () => {
        if (fail) throw { kind: 'busy' };
        return null;
      },
    });
    render(<App />);
    expect(await screen.findByText('2 bekleyen bildirimin var.')).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Bu bildirimi kapat' }));
    expect(
      await screen.findByText('Klauvie şu an meşgul. Biraz sonra yeniden dene.'),
    ).toBeVisible();
    expect(screen.getByText('2 bekleyen bildirimin var.')).toBeVisible();

    fail = false;
    await user.click(screen.getByRole('button', { name: 'Bu bildirimi kapat' }));
    await waitFor(() => expect(screen.queryByText('2 bekleyen bildirimin var.')).toBeNull());
  });

  it('tells a failed first load and retries without restarting the runtime', async () => {
    const user = userEvent.setup();
    backend(populated(), { dashboard: () => Promise.reject({ kind: 'timeout' }) });
    render(<App />);
    expect(await screen.findByText('Panel verileri alınamadı.')).toBeVisible();

    backend(populated());
    await user.click(screen.getByRole('button', { name: 'Yeniden dene' }));
    expect(await screen.findByRole('article', { name: 'klauvie' })).toBeVisible();
    expect(invoke.mock.calls.map((call) => call[0])).not.toContain('retry_runtime');
  });

  it('shows the startup failure page when nothing can be shown', async () => {
    backend(dashboard({ health: health({ startupFailed: true }) }));
    render(<App />);
    expect(await screen.findByText('Klauvie başlatılamadı.')).toBeVisible();
  });
});

describe('Language', () => {
  async function choose(user: ReturnType<typeof userEvent.setup>, current: string, name: string) {
    await user.click(screen.getByRole('button', { name: new RegExp(`^${current} `) }));
    await user.click(await screen.findByRole('option', { name }));
  }

  it('switches the whole screen at once, remembers the choice and tells the tray', async () => {
    const user = userEvent.setup();
    backend(populated());
    const { container } = render(<App />);
    expect(await screen.findByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();

    await user.click(screen.getByRole('button', { name: 'Ayarlar' }));
    expect(screen.getByRole('heading', { level: 1, name: 'Ayarlar' })).toBeVisible();
    await choose(user, 'Dil', 'English');
    expect(screen.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
    expect(screen.getByRole('navigation', { name: 'Main navigation' })).toBeVisible();
    expect(screen.getByText('Monitoring')).toBeVisible();
    expect(document.documentElement.lang).toBe('en');
    expect(window.localStorage.getItem(LANGUAGE_STORAGE_KEY)).toBe('en');
    expect(invoke).toHaveBeenCalledWith('set_tray_language', { language: 'en' });
    await expectNoAxeViolations(container);

    await choose(user, 'Language', 'Türkçe');
    expect(screen.getByRole('heading', { level: 1, name: 'Ayarlar' })).toBeVisible();
    expect(document.documentElement.lang).toBe('tr');
    expect(invoke).toHaveBeenLastCalledWith('set_tray_language', { language: 'tr' });

    // Back returns to the screen Settings was opened from.
    await user.click(screen.getByRole('button', { name: 'Geri' }));
    expect(screen.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Geri' })).not.toBeInTheDocument();
  });

  it('opens Settings from the bottom of the sidebar and returns to the screen it came from', async () => {
    const user = userEvent.setup();
    backend(populated());
    render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Geçmiş oturumlar' }));
    await user.click(screen.getByRole('button', { name: 'Ayarlar' }));
    expect(screen.getByRole('button', { name: 'Ayarlar' })).toHaveAttribute('aria-current', 'page');
    // Settings has no provider filter and no bell; "Bildirimler" there is only a section.
    expect(screen.queryByRole('button', { name: /^Sağlayıcı / })).not.toBeInTheDocument();
    expect(
      screen.queryByRole('button', { name: /Bildirimler/, expanded: false }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Geri' }));
    expect(screen.getByRole('heading', { level: 1, name: 'Geçmiş oturumlar' })).toBeVisible();
  });

  it('gives Vie every live notice once, whatever screen is open', async () => {
    const add = vi.spyOn(announcer, 'add').mockImplementation(() => undefined);
    const user = userEvent.setup();
    backend(populated());
    render(<App />);
    const send = (notice: PopupView) =>
      act(() => listeners.get('notice://live')?.forEach((handler) => handler({ payload: notice })));
    const ask: PopupView = {
      id: '1',
      priority: 'p1',
      kind: 'question',
      provider: 'claude',
      project: null,
      limit: null,
      more: 0,
    };
    let id = 1;
    for (const name of ['Oturumlar', 'Geçmiş oturumlar', 'Ayarlar']) {
      await user.click(await screen.findByRole('button', { name }));
      send({ ...ask, id: String(id) });
      expect(add).toHaveBeenCalledTimes(id);
      id += 1;
    }
    await user.click(screen.getByRole('button', { name: 'Entegrasyonlar' }));
    send({ ...ask, id: String(id) });
    expect(add).toHaveBeenCalledTimes(id);
    expect(screen.queryByText(/limiti/)).not.toBeInTheDocument();
    add.mockRestore();
  });

  it('plays the animation previews on the Sessions screen, next to the desk Vie', async () => {
    const user = userEvent.setup();
    backend(populated());
    render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Ayarlar' }));
    await user.click(screen.getByRole('button', { name: 'Vie ve kişiselleştirme' }));
    await user.click(screen.getByRole('button', { name: 'Animasyonları dene' }));
    expect(screen.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    expect(screen.getByRole('complementary', { name: 'Animasyonları dene' })).toBeVisible();
    // The panel's own title is the only one: the list inside does not repeat it.
    expect(screen.getAllByRole('heading', { name: 'Animasyonları dene' })).toHaveLength(1);
  });

  it('starts in the stored language and keeps working when the tray call fails', async () => {
    setLanguagePreference('en');
    backend(populated(), {
      set_tray_language: () => {
        throw { kind: 'internal' };
      },
    });
    const { container } = render(<App />);
    expect(await screen.findByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
    expect(await screen.findByRole('article', { name: 'klauvie' })).toBeVisible();
    await expectNoAxeViolations(container);
  });

  it('shows the session drawer in English without a11y violations', async () => {
    const user = userEvent.setup();
    setLanguagePreference('en');
    backend(populated());
    const { container } = render(<App />);
    await user.click(await screen.findByRole('button', { name: /^klauvie .*Open details$/ }));
    expect(await screen.findByRole('complementary', { name: 'klauvie' })).toBeVisible();
    await expectNoAxeViolations(container);
    expect(document.body.textContent ?? '').not.toMatch(/Ayrıntı|Oturum|Kapat/);
  });

  it('translates the Integrations screen and its errors, and has no a11y violations', async () => {
    const user = userEvent.setup();
    setLanguagePreference('en');
    backend(populated());
    const { container } = render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Settings' }));
    await user.click(screen.getByRole('button', { name: 'Integrations' }));
    expect(await screen.findByRole('heading', { name: 'Claude Code' })).toBeVisible();
    expect(screen.getByRole('heading', { name: 'Codex' })).toBeVisible();
    expect(screen.getAllByText('Not set up').length).toBeGreaterThan(0);
    await expectNoAxeViolations(container);
  });

  it('re-translates a failed first load when the language changes', async () => {
    const user = userEvent.setup();
    backend(populated(), { dashboard: () => Promise.reject({ kind: 'timeout' }) });
    render(<App />);
    expect(await screen.findByText('Panel verileri alınamadı.')).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Ayarlar' }));
    await choose(user, 'Dil', 'English');
    await user.click(screen.getByRole('button', { name: 'Back' }));
    expect(await screen.findByText("Dashboard data couldn't be loaded.")).toBeVisible();
  });
});

const startOfToday = () => new Date().setHours(0, 0, 0, 0);

describe('Notification centre in the shell', () => {
  const unreadCounts = [
    {
      provider: 'claude' as const,
      kind: { kind: 'readyToReview' as const },
      priority: 'p2' as const,
      read: false,
      dismissed: false,
      count: 3,
    },
    {
      provider: 'codex' as const,
      kind: { kind: 'readyToReview' as const },
      priority: 'p2' as const,
      read: false,
      dismissed: false,
      count: 2,
    },
    {
      provider: 'claude' as const,
      kind: { kind: 'readyToReview' as const },
      priority: 'p2' as const,
      read: true,
      dismissed: false,
      count: 5,
    },
    {
      provider: 'claude' as const,
      kind: { kind: 'readyToReview' as const },
      priority: 'p2' as const,
      read: false,
      dismissed: true,
      count: 4,
    },
  ];
  const centerView = (
    items = [
      {
        // The shell reads the real clock, so the note is made a minute ago.
        notification: notification({
          sessionId: 's-wait',
          createdAt: Math.max(Date.now() - 60_000, startOfToday()),
        }),
        projectName: 'klauvie',
      },
    ],
  ) => ({
    revision: '1',
    items,
    total: items.length,
    more: false,
    canGrow: true,
    through: '500',
    counts: { unread: items.length, read: 0, dismissed: 0 },
    totals: { unread: items.length, read: 0, dismissed: 0 },
    projects: [{ name: 'klauvie', count: items.length }],
  });

  it('puts the unread count of every provider on the bell', async () => {
    backend(populated({ notificationCounts: unreadCounts }));
    render(<App />);
    expect(
      await screen.findByRole('button', { name: /Bildirimler, 5 okunmamış bildirim/ }),
    ).toBeVisible();
  });

  it('shows no badge without unread notifications', async () => {
    backend(populated({ notificationCounts: [{ ...unreadCounts[2]! }] }));
    render(<App />);
    expect(await screen.findByRole('button', { name: 'Bildirimler' })).toBeVisible();
  });

  it('opens the history drawer with the real history and no provider picker', async () => {
    const user = userEvent.setup();
    backend(populated({ notificationCounts: unreadCounts }), {
      notification_center: () => centerView(),
    });
    const { container } = render(<App />);
    await user.click(await screen.findByRole('button', { name: /^Bildirimler/ }));
    const drawer = await screen.findByRole('complementary', { name: 'Bildirimler' });
    expect(within(drawer).getByRole('list', { name: 'Bugün' })).toBeVisible();
    await expectNoAxeViolations(container);
  });

  it('opens a session’s detail panel from a row and closes it when leaving for Settings', async () => {
    const user = userEvent.setup();
    backend(populated(), { notification_center: () => centerView() });
    render(<App />);
    await user.click(await screen.findByRole('button', { name: /^Bildirimler/ }));
    await user.click(await screen.findByRole('button', { name: 'Ayrıntıyı aç: klauvie' }));
    expect(await screen.findByRole('complementary', { name: 'klauvie' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Ayarlar' }));
    expect(screen.queryByRole('complementary')).toBeNull();
  });

  it('opens Integrations in Settings from an empty desk, and always starts at General otherwise', async () => {
    const user = userEvent.setup();
    backend(dashboard());
    render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Entegrasyonları kontrol et' }));
    expect(screen.getByRole('heading', { level: 2, name: 'Entegrasyonlar' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Entegrasyonlar' })).toHaveAttribute(
      'aria-current',
      'true',
    );
    await user.click(screen.getByRole('button', { name: 'Geri' }));
    expect(screen.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    const sidebar = screen.getByRole('navigation', { name: 'Ana gezinme' });
    expect(
      within(sidebar)
        .getAllByRole('button')
        .map((b) => b.textContent),
    ).toEqual(['Oturumlar', 'Geçmiş oturumlar', 'Ayarlar']);
    await user.click(within(sidebar).getByRole('button', { name: 'Ayarlar' }));
    expect(screen.getByRole('heading', { level: 2, name: 'Genel' })).toBeVisible();
  });

  it('changes notifications without calling anything that touches sessions or trust', async () => {
    const user = userEvent.setup();
    const change = vi.fn(() => ({ affected: 1, complete: true }));
    backend(populated({ notificationCounts: unreadCounts }), {
      notification_center: () => centerView(),
      change_notifications: change,
    });
    render(<App />);
    await user.click(await screen.findByRole('button', { name: /^Bildirimler/ }));
    await user.click(await screen.findByRole('button', { name: 'Okundu işaretle: klauvie' }));
    await waitFor(() => expect(change).toHaveBeenCalledTimes(1));
    const commands = invoke.mock.calls.map((call) => call[0]);
    for (const forbidden of [
      'approve_panel_trust',
      'revoke_panel_trust',
      'open_workspace_folder',
      'open_session',
      'retry_runtime',
    ]) {
      expect(commands).not.toContain(forbidden);
    }
    // The shell reads the dashboard again, so the badge and Vie's notes follow.
    await waitFor(() =>
      expect(commands.filter((name) => name === 'dashboard').length).toBeGreaterThan(1),
    );
  });
});
