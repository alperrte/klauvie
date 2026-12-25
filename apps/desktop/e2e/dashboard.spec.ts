import { expect, test } from '@playwright/test';

import {
  expectNoAxeViolations,
  noHorizontalOverflow,
  open,
  openIntegrations,
  vieLoaded,
} from './helpers';
import { centerHistory, populated, richContent, trustView } from './fixtures';
import { callsOf, commandsOf, emitEvent, replaceDashboard, type MockSetup } from './tauri-mock';
import {
  dashboard,
  notification,
  session,
  counts,
  NOW,
  MINUTE,
  health,
} from '../src/test/factories';

const setup = (): MockSetup => ({ dashboard: populated(), trust: trustView() });

test.describe('Dashboard', () => {
  test('groups open sessions by project and keeps last-known apart', async ({ page }) => {
    await open(page, setup());
    await expect(page.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: /^Açık oturumlar/ })).toBeVisible();
    const groups = page.getByRole('group', { name: 'Projelere göre oturumlar' });
    await expect(groups.getByRole('region', { name: 'klauvie' })).toBeVisible();
    await expect(groups.getByRole('article', { name: 'klauvie' })).toBeVisible();
    await expect(groups.getByRole('article', { name: 'notlar-api' })).toBeVisible();
    // The previous run's sessions wait behind their own heading, folded.
    await expect(page.getByRole('article', { name: 'eski-proje' })).toBeHidden();
    const lastKnown = page.getByRole('button', { name: /^Son görülen/ });
    await expect(lastKnown).toHaveAttribute('aria-expanded', 'false');
    await lastKnown.click();
    await expect(page.getByRole('article', { name: 'eski-proje' })).toBeVisible();
    await expect(page.getByText('İzleniyor')).toBeVisible();
  });

  test('provider filter asks the backend and narrows the list', async ({ page }) => {
    await open(page, setup());
    await page.getByRole('button', { name: /^Sağlayıcı/ }).click();
    await page.getByRole('option', { name: 'Codex' }).click();
    await expect(page.getByRole('article', { name: 'notlar-api' })).toBeVisible();
    await expect(page.getByRole('article', { name: 'klauvie' })).toHaveCount(0);
    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'select_provider')?.args).toEqual({ provider: 'codex' });

    await page.getByRole('button', { name: /^Sağlayıcı/ }).click();
    await page.getByRole('option', { name: 'Tüm sağlayıcılar' }).click();
    await expect(page.getByRole('article', { name: 'klauvie' })).toBeVisible();
  });

  test('opens the session detail from a card and closes it again', async ({ page }) => {
    await open(page, setup());
    await page.getByRole('button', { name: 'klauvie', exact: true }).click();
    const drawer = page.getByRole('complementary', { name: 'klauvie' });
    await expect(drawer).toBeVisible();
    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'session_notifications')?.args).toEqual({
      session: { provider: 'claude', sessionId: 's-wait' },
    });
    expect(await commandsOf(page)).not.toContain('mark_read');
    await drawer.getByRole('button', { name: 'Oturuma git' }).click();
    await expect
      .poll(async () => (await callsOf(page)).find((c) => c.cmd === 'open_session')?.args)
      .toEqual({ session: { provider: 'claude', sessionId: 's-wait' } });
  });

  test('shows the empty desk and the §10.3 empty state without sessions', async ({ page }) => {
    await open(page, { dashboard: dashboard(), trust: trustView() });
    await expect(page.getByText('Henüz oturum yok.')).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Masa boş, okunmamış not yok.' })).toBeVisible();
  });
});

// Every other test in the main window runs without the model (see `open`).
test('Vie stands on the desk in 3D and replaces the still picture', async ({ page }) => {
  await open(page, setup(), undefined, { threeD: true });
  const usesWebgl = await page.evaluate(
    () => !!document.createElement('canvas').getContext('webgl2'),
  );
  test.skip(!usesWebgl, 'this browser has no WebGL2; the 3D path cannot run here');
  const vie = page.locator('.desk-vie');
  await vieLoaded(vie);
  await expect(vie).toHaveAttribute('data-vie-phase', 'ready');
  await expect(vie.locator('img')).toHaveCount(0);
  await expect(page.locator('.desk-stage canvas')).toHaveCount(1);
});

test.describe('Vie desk (post-it selection)', () => {
  test('one note per session, unread or still waiting, most urgent first', async ({ page }) => {
    const a = session({ sessionId: 'a', projectName: 'alfa' });
    const b = session({ sessionId: 'b', projectName: 'beta', state: { kind: 'readyToReview' } });
    // Its read note leaves the desk because the session has moved on (a read P1 stays only while
    // its session still waits).
    const c = session({ sessionId: 'c', projectName: 'gama', state: { kind: 'activityObserved' } });
    const view = dashboard({
      sections: { waiting: [a, c], review: [b] },
      sessionCounts: counts([a, b, c]),
      notifications: [
        notification({
          sessionId: 'b',
          priority: 'p2',
          kind: { kind: 'readyToReview' },
          createdAt: NOW,
        }),
        notification({ sessionId: 'a', createdAt: NOW - 5 * MINUTE }),
        notification({
          sessionId: 'a',
          priority: 'p2',
          kind: { kind: 'readyToReview' },
          createdAt: NOW,
        }),
        notification({ sessionId: 'c', readAt: NOW - MINUTE }),
      ],
    });
    await open(page, { dashboard: view, trust: trustView() });
    const notes = page.getByRole('list', { name: /Vie'nin notları/ }).getByRole('button');
    await expect(notes).toHaveCount(2);
    await expect(notes.nth(0)).toHaveAccessibleName(/^alfa /);
    await expect(notes.nth(1)).toHaveAccessibleName(/^beta /);
  });

  test('a new notification becomes a note while the window is open', async ({ page }) => {
    const working = session({ sessionId: 'a', projectName: 'alfa' });
    const before = dashboard({
      sections: { other: [{ ...working, state: { kind: 'activityObserved' } }] },
      sessionCounts: counts([{ ...working, state: { kind: 'activityObserved' } }]),
    });
    await open(page, { dashboard: before, trust: trustView() });
    await expect(page.getByRole('heading', { name: 'Masa boş, okunmamış not yok.' })).toBeVisible();

    const done = session({ ...working, state: { kind: 'readyToReview' } });
    const after = dashboard({
      revision: String(BigInt(before.revision) + 1n),
      sections: { review: [done] },
      sessionCounts: counts([done]),
      notifications: [
        notification({
          sessionId: 'a',
          priority: 'p2',
          kind: { kind: 'readyToReview' },
          createdAt: NOW,
        }),
      ],
    });
    await replaceDashboard(page, after);
    await emitEvent(page, 'dashboard://changed', after.revision);
    const notes = page.getByRole('list', { name: /Vie'nin notları/ }).getByRole('button');
    await expect(notes).toHaveCount(1);
    await expect(notes.first()).toHaveAccessibleName(/^alfa /);
  });
});

test.describe('Opening reads, only Dismiss dismisses', () => {
  test('opening the panel marks its notes read once and leaves them open', async ({ page }) => {
    // The stored history holds the same notes, so the change reaches the panel as in the real app.
    await open(page, { ...setup(), history: centerHistory() });
    await page.getByRole('button', { name: 'klauvie', exact: true }).click();
    const drawer = page.getByRole('complementary', { name: 'klauvie' });
    await expect(drawer.getByText(/· okundu /)).toBeVisible();
    await expect(drawer.getByRole('button', { name: /okundu/i })).toHaveCount(0);
    expect(await commandsOf(page)).not.toContain('dismiss');

    await drawer.getByRole('button', { name: 'Kapat', exact: true }).click();
    await expect(drawer.getByText('Bu oturum için açık bildirim yok.')).toBeVisible();
    const calls = await callsOf(page);
    expect(calls.filter((c) => c.cmd === 'change_notifications')).toHaveLength(1);
    expect(calls.filter((c) => c.cmd === 'dismiss')).toHaveLength(1);
  });
});

test.describe('IPC contract and security', () => {
  test('only ids cross the boundary, never paths', async ({ page }) => {
    await open(page, setup());
    await page.getByRole('button', { name: 'Klasörü aç: klauvie' }).click();
    await page.getByRole('button', { name: 'klauvie', exact: true }).click();
    await expect(page.getByRole('complementary', { name: 'klauvie' })).toBeVisible();
    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'open_workspace_folder')?.args).toEqual({
      session: { provider: 'claude', sessionId: 's-wait' },
    });
    expect(JSON.stringify(calls)).not.toContain('secret');
    expect(JSON.stringify(calls)).not.toContain('C:\\');
  });

  test('calls only the known commands', async ({ page }) => {
    await open(page, setup());
    await openIntegrations(page);
    const known = new Set([
      'onboarding',
      'dashboard',
      'select_provider',
      'show_more_sessions',
      'session_notifications',
      'show_more_notifications',
      'health',
      'mark_read',
      'dismiss',
      'acknowledge_pending_summary',
      'retry_runtime',
      'open_workspace_folder',
      'environment',
      'bridge_connected',
      'panel_trust',
      'check_panel_trust',
      'approve_panel_trust',
      'revoke_panel_trust',
      'set_tray_language',
      'usage_limits',
      'update_install',
    ]);
    for (const { cmd } of await callsOf(page)) expect(known.has(cmd)).toBe(true);
  });

  test('ships a strict CSP and makes no remote requests', async ({ page }) => {
    const remote: string[] = [];
    page.on('request', (r) => {
      const url = new URL(r.url());
      if (url.hostname !== '127.0.0.1' && url.protocol.startsWith('http')) remote.push(r.url());
    });
    await open(page, setup());
    await expect(page.getByRole('article', { name: 'klauvie' })).toBeVisible();
    expect(remote).toEqual([]);
    // The CSP itself is enforced by Tauri (tauri.conf.json); the page must not need inline scripts.
    expect(await page.locator('script:not([src])').count()).toBe(0);
  });
});

test.describe('Regressions', () => {
  test('pending summary hides once acknowledged, and comes back if that fails', async ({
    page,
  }) => {
    const base = setup();
    base.dashboard.pendingSummary = { count: 2 };
    // KL-014G.1 §11: the line counts what the bell counts (unread, not dismissed).
    base.dashboard.notificationCounts = [
      {
        provider: 'claude',
        kind: { kind: 'readyToReview' },
        priority: 'p2',
        read: false,
        dismissed: false,
        count: 2,
      },
    ];
    base.failures = { acknowledge_pending_summary: { kind: 'busy' } };
    await open(page, base);
    await expect(page.getByText('2 bekleyen bildirimin var.')).toBeVisible();
    await page.getByRole('button', { name: 'Bu bildirimi kapat' }).click();
    await expect(page.getByText('Klauvie şu an meşgul. Biraz sonra yeniden dene.')).toBeVisible();
    await expect(page.getByText('2 bekleyen bildirimin var.')).toBeVisible();
  });

  test('startup failure takes the page only when there is nothing to show', async ({ page }) => {
    await open(page, {
      dashboard: dashboard({ health: health({ startupFailed: true }) }),
      trust: trustView(),
    });
    await expect(page.getByText('Klauvie başlatılamadı.')).toBeVisible();
  });

  test('the longest reason a session was not shown fits the narrow panel', async ({ page }) => {
    const base = setup();
    base.failures = { open_session: { kind: 'session', reason: 'ambiguous' } };
    await open(page, base, { width: 800, height: 600 });
    await page.getByRole('button', { name: 'klauvie', exact: true }).click();
    const drawer = page.getByRole('complementary', { name: 'klauvie' });
    const go = drawer.getByRole('button', { name: 'Oturuma git' });
    await go.click();
    const reason = drawer.getByText(/^Bu proje birden çok pencerede açık\./);
    await expect(reason).toBeInViewport({ ratio: 1 });
    await expect(go).toBeInViewport({ ratio: 1 });
    expect(await reason.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
  });

  test('a long session name never cuts the project name', async ({ page }) => {
    await open(page, { dashboard: richContent(), trust: trustView() }, { width: 800, height: 600 });
    for (const name of ['klauvie', 'notlar-api']) {
      const project = page
        .getByRole('article', { name })
        .getByRole('button', { name, exact: true });
      expect(await project.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    }
  });

  test('a folder error shows a typed toast, not a crash', async ({ page }) => {
    const base = setup();
    base.failures = { open_workspace_folder: { kind: 'folder', reason: 'networkLocation' } };
    await open(page, base);
    await page.getByRole('button', { name: 'Klasörü aç: klauvie' }).click();
    await expect(page.getByText('Ağ konumları güvenlik nedeniyle açılmıyor.')).toBeVisible();
    await expect(page.getByRole('article', { name: 'klauvie' })).toBeVisible();
  });
});

test.describe('Responsive and accessibility', () => {
  test('800px: sidebar is compact, 1280px: sidebar shows labels', async ({ page }) => {
    await open(page, setup(), { width: 800, height: 600 });
    const nav = page.getByRole('navigation', { name: 'Ana gezinme' });
    const narrow = (await nav.boundingBox())?.width ?? 0;
    await page.setViewportSize({ width: 1280, height: 800 });
    const wide = (await nav.boundingBox())?.width ?? 0;
    expect(narrow).toBeLessThan(wide);
  });

  for (const size of [
    { width: 1280, height: 800 },
    { width: 1024, height: 700 },
    { width: 800, height: 600 },
  ]) {
    test(`${size.width}px: no horizontal overflow, no axe violations`, async ({ page }) => {
      await open(page, setup(), size);
      await expect(page.getByRole('article', { name: 'klauvie' })).toBeVisible();
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
    });
  }

  test('800px: drawer still opens without overflow', async ({ page }) => {
    await open(page, setup(), { width: 800, height: 600 });
    await page.getByRole('button', { name: 'klauvie', exact: true }).click();
    await expect(page.getByRole('complementary', { name: 'klauvie' })).toBeVisible();
    await noHorizontalOverflow(page);
  });

  test('keyboard: Tab reaches the first card action with a visible focus ring', async ({
    page,
  }) => {
    await open(page, setup());
    await expect(page.getByRole('article', { name: 'klauvie' })).toBeVisible();
    // Navigation (3, settings included), the bell and the provider filter, then the first desk
    // note.
    for (let i = 0; i < 6; i += 1) await page.keyboard.press('Tab');
    const outline = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement;
      const s = getComputedStyle(el);
      return { tag: el.tagName, label: el.getAttribute('aria-label'), style: s.outlineStyle };
    });
    expect(outline.tag).toBe('BUTTON');
    expect(outline.label).toMatch(/Ayrıntıyı aç$/);
    expect(outline.style).not.toBe('none');
  });
});

test.describe('Desk notes beside the detail panel and their hover preview', () => {
  for (const size of [
    { width: 1280, height: 800 },
    { width: 1184, height: 760 },
    { width: 1024, height: 700 },
    { width: 800, height: 600 },
  ]) {
    test(`${size.width}px: notes keep a readable width with the panel open, preview stays inside`, async ({
      page,
    }) => {
      await open(page, { dashboard: richContent(), trust: trustView() }, size);
      const notes = page.getByRole('list', { name: /Vie'nin notları/ }).getByRole('button');
      await expect(notes).toHaveCount(2);
      await page.getByRole('button', { name: 'klauvie', exact: true }).click();
      await expect(page.getByRole('complementary', { name: 'klauvie' })).toBeVisible();
      for (const note of await notes.all()) {
        expect((await note.boundingBox())?.width ?? 0).toBeGreaterThanOrEqual(139);
      }
      await noHorizontalOverflow(page);

      const first = notes.first();
      await first.hover();
      const tip = page.getByRole('tooltip');
      await expect(tip).toBeVisible();
      const box = await tip.boundingBox();
      expect(box?.x ?? -1).toBeGreaterThanOrEqual(0);
      expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(size.width);
      // The open panel paints above the desk, so the preview ends before it, never under it.
      const panel = await page.getByRole('complementary', { name: 'klauvie' }).boundingBox();
      expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(panel?.x ?? 0);
      await noHorizontalOverflow(page);
      // The pointer can travel onto the preview and rest there; Esc then closes it.
      await tip.hover();
      await page.waitForTimeout(500);
      await expect(tip).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(tip).toHaveCount(0);
      await first.hover();
      await expect(tip).toBeVisible();
      await page.mouse.move(2, 2);
      await expect(tip).toHaveCount(0);
      // Hovering only previews: nothing was read or dismissed.
      const cmds = await commandsOf(page);
      expect(cmds.filter((c) => /read|dismiss/i.test(c))).toEqual([]);
    });
  }
});
