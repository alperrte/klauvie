import { expect, test, type Page } from '@playwright/test';

import { centerHistory, longHistory, populated, trustView } from './fixtures';
import { expectNoAxeViolations, noHorizontalOverflow, open } from './helpers';
import { callsOf, commandsOf, type MockSetup } from './tauri-mock';

const setup = (history = centerHistory()): MockSetup => ({
  dashboard: populated(),
  trust: trustView(),
  history,
});

const nav = (page: Page) => page.getByRole('navigation', { name: 'Ana gezinme' });
// The history opens from the bell on the Sessions screen; the sidebar has no such tab.
const tab = (page: Page) =>
  page.locator('header.top').getByRole('button', { name: /^Bildirimler/ });
const drawer = (page: Page) => page.getByRole('complementary', { name: 'Bildirimler' });
const rows = (page: Page) => page.getByRole('checkbox', { name: /^Seç: / });
// Two tabs (KL-014G.2 §21): New holds the unread notes, Earlier the read and dismissed ones.
const newTab = (page: Page) => drawer(page).getByRole('radio', { name: /^Yeni/ });
const earlierTab = (page: Page) => drawer(page).getByRole('radio', { name: /^Geçmiş/ });

async function openCenter(
  page: Page,
  history = centerHistory(),
  size?: { width: number; height: number },
) {
  await open(page, setup(history), size);
  await tab(page).click();
  await expect(drawer(page)).toBeVisible();
  await expect(rows(page).first()).toBeVisible();
}

test.describe('Notification history drawer', () => {
  test('the sidebar has no notifications tab; the bell carries the unread count', async ({
    page,
  }) => {
    await open(page, setup());
    // Sessions and history, with settings apart at the bottom.
    await expect(nav(page).getByRole('button')).toHaveCount(3);
    await expect(nav(page).getByRole('button', { name: /^Bildirimler/ })).toHaveCount(0);
    await expect(tab(page)).toHaveAttribute('aria-expanded', 'false');
    await expect(page.getByRole('article', { name: 'klauvie' })).toBeVisible();
    await tab(page).click();
    await expect(tab(page)).toHaveAttribute('aria-expanded', 'true');
    // The Sessions list stays behind the drawer; closing returns to it.
    await page.keyboard.press('Escape');
    await expect(drawer(page)).toHaveCount(0);
    await expect(tab(page)).toHaveAttribute('aria-expanded', 'false');
    await expect(page.getByRole('article', { name: 'klauvie' })).toBeVisible();
  });

  test('lists the stored history by day, with the unread count on the bell', async ({ page }) => {
    await open(page, setup());
    await expect(tab(page)).toHaveAccessibleName(/^Bildirimler\s*, 3 okunmamış bildirim$/);
    await tab(page).click();
    // The centre opens on New: today's three unread notes.
    await expect(page.getByRole('radio', { name: 'Yeni, 3 bildirim' })).toBeChecked();
    await expect(page.getByRole('radio', { name: 'Geçmiş, 3 bildirim' })).toBeVisible();
    await expect(page.getByRole('list', { name: 'Bugün' })).toBeVisible();
    await expect(rows(page)).toHaveCount(3);
    // The saved question and permission text are shown as received.
    await expect(page.getByText('Which storage should the cache use?').first()).toBeVisible();
    await earlierTab(page).click();
    await expect(page.getByRole('list', { name: 'Dün' })).toBeVisible();
    await expect(rows(page)).toHaveCount(3);
  });

  test('has no accessibility violations', async ({ page }) => {
    await openCenter(page);
    await expectNoAxeViolations(page);
  });

  test('the two tabs narrow the list through the backend', async ({ page }) => {
    await openCenter(page);
    await expect(newTab(page)).toBeChecked();
    await expect(rows(page)).toHaveCount(3);
    await earlierTab(page).click();
    await expect(earlierTab(page)).toBeChecked();
    // Read and dismissed notes together.
    await expect(rows(page)).toHaveCount(3);
    await newTab(page).click();
    await expect(rows(page)).toHaveCount(3);
    const statuses = (await callsOf(page))
      .filter((c) => c.cmd === 'notification_center')
      .map((c) => (c.args as { query: { filter: { status: string } } }).query.filter.status);
    expect(statuses).toContain('unread');
    expect(statuses).toContain('earlier');
    // The old filters are gone: only search and the tabs remain.
    await expect(drawer(page).getByRole('button', { name: /^Sağlayıcı/ })).toHaveCount(0);
  });

  test('goes to the session of a new note and of old ones, without opening the row', async ({
    page,
  }) => {
    await openCenter(page);
    const go = (project: string) =>
      drawer(page).getByRole('button', { name: `Oturuma git: ${project}` });
    await go('klauvie').first().click();
    // Shown, so it is read: the bell follows and the note moves to Earlier.
    await expect(tab(page)).toHaveAccessibleName(/^Bildirimler\s*, 2 okunmamış bildirim$/);
    await earlierTab(page).click();
    await expect(rows(page)).toHaveCount(4);
    await go('eski-proje').click();
    await expect
      .poll(async () =>
        (await callsOf(page)).filter((c) => c.cmd === 'open_session').map((c) => c.args),
      )
      .toEqual([
        { session: { provider: 'claude', sessionId: 's-wait' } },
        { session: { provider: 'claude', sessionId: 's-stale' } },
      ]);
    const marks = (await callsOf(page)).filter((c) => c.cmd === 'change_notifications');
    expect(marks.map((c) => c.args)).toEqual([
      { change: { action: 'markRead', target: { kind: 'receipts', receipts: ['11'] } } },
    ]);
  });

  // One page per test: four of them in one test used up the time limit on a slow CI machine.
  for (const width of [320, 480, 800, 1280]) {
    test(`a session that was not shown says why in its row at ${width}px and leaves the note unread`, async ({
      page,
    }) => {
      await open(
        page,
        { ...setup(), failures: { open_session: { kind: 'session', reason: 'ambiguous' } } },
        { width, height: 760 },
      );
      await tab(page).click();
      await drawer(page).getByRole('button', { name: 'Oturuma git: klauvie' }).first().click();
      await expect(drawer(page).getByRole('alert')).toHaveText(/birden çok pencerede açık/);
      await expect(tab(page)).toHaveAccessibleName(/^Bildirimler\s*, 3 okunmamış bildirim$/);
      // At 320 px the Sessions screen behind the drawer is already wider than the window (the app
      // itself never gets below 800 px), so there only the rows are measured.
      if (width > 320) await noHorizontalOverflow(page);
      // Nothing in a row sticks out of it.
      const cut = await page.locator('.crow').evaluateAll((list) =>
        list.flatMap((row) => {
          const box = row.getBoundingClientRect();
          return [...row.querySelectorAll('button, .crow-main > *')]
            .map((el) => el.getBoundingClientRect())
            .filter((r) => r.left < box.left - 0.5 || r.right > box.right + 0.5)
            .map((r) => [r.left, r.right]);
        }),
      );
      expect(cut, `${width} px`).toEqual([]);
      await expectNoAxeViolations(page);
    });
  }

  test('searches project names', async ({ page }) => {
    await openCenter(page);
    await page.getByRole('searchbox', { name: 'Bildirimlerde ara' }).fill('notlar');
    await expect(rows(page)).toHaveCount(1);
    await page.getByRole('searchbox', { name: 'Bildirimlerde ara' }).fill('yokboyle');
    await expect(page.getByText('Buna uyan bir şey yok.')).toBeVisible();
  });

  test('marking one note read moves the bell counter and leaves the agents alone', async ({
    page,
  }) => {
    await openCenter(page);
    await page.getByRole('button', { name: 'Okundu işaretle: klauvie' }).first().click();
    await expect(tab(page)).toHaveAccessibleName(/^Bildirimler\s*, 2 okunmamış bildirim$/);
    const change = (await callsOf(page)).find((c) => c.cmd === 'change_notifications');
    expect(change?.args).toMatchObject({ change: { action: 'markRead' } });

    // Sessions, their states and the trust records were not part of it.
    await page.keyboard.press('Escape');
    await expect(drawer(page)).toHaveCount(0);
    await expect(page.getByRole('article', { name: 'klauvie' })).toBeVisible();
    await expect(page.getByRole('article', { name: 'notlar-api' })).toBeVisible();
    await expect(page.getByRole('button', { name: /^Son görülen/ })).toBeVisible();
    const commands = await commandsOf(page);
    for (const forbidden of ['approve_panel_trust', 'revoke_panel_trust', 'retry_runtime']) {
      expect(commands).not.toContain(forbidden);
    }
  });

  test('deleting a selection asks first, names the count and updates the counter', async ({
    page,
  }) => {
    await openCenter(page);
    await rows(page).nth(0).check();
    await rows(page).nth(1).check();
    const bar = page.getByRole('region', { name: 'Seçime uygulanacak işlemler' });
    await expect(bar).toBeVisible();
    await bar.getByRole('button', { name: 'Sil' }).click();

    const dialog = page.getByRole('alertdialog', { name: '2 bildirim silinsin mi?' });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText('geri alınamaz');
    await expect(dialog.getByRole('button', { name: 'Vazgeç' })).toBeFocused();
    await dialog.getByRole('button', { name: 'Vazgeç' }).click();
    await expect(dialog).toHaveCount(0);
    await expect(rows(page)).toHaveCount(3);
    expect(await commandsOf(page)).not.toContain('change_notifications');

    await bar.getByRole('button', { name: 'Sil' }).click();
    await page.getByRole('button', { name: 'Kalıcı olarak sil' }).click();
    await expect(rows(page)).toHaveCount(1);
    await expect(tab(page)).toHaveAccessibleName(/^Bildirimler\s*, 1 okunmamış bildirim$/);
    const change = (await callsOf(page)).find((c) => c.cmd === 'change_notifications');
    expect(change?.args).toMatchObject({
      change: { action: 'delete', target: { kind: 'receipts' } },
    });
  });

  test('clearing the history asks first, names the count and keeps the new notes', async ({
    page,
  }) => {
    await openCenter(page);
    await drawer(page).getByRole('button', { name: 'Geçmişi temizle' }).click();
    const dialog = page.getByRole('alertdialog', {
      name: '3 geçmiş bildirimin hepsi temizlensin mi?',
    });
    await expect(dialog).toContainText('geri alınamaz');
    await dialog.getByRole('button', { name: 'Geçmişi temizle' }).click();
    await expect(dialog).toHaveCount(0);
    // The unread ones stay.
    await expect(rows(page)).toHaveCount(3);
    await expect(tab(page)).toHaveAccessibleName(/^Bildirimler\s*, 3 okunmamış bildirim$/);
    await earlierTab(page).click();
    await expect(page.getByText('Geçmişte henüz bir şey yok.')).toBeVisible();
    const change = (await callsOf(page)).find((c) => c.cmd === 'change_notifications');
    expect(change?.args).toMatchObject({
      change: { action: 'delete', target: { kind: 'matching', filter: { status: 'earlier' } } },
    });
  });

  test('reads a long history in controlled steps', async ({ page }) => {
    // Half of them unread: 120 on the New tab.
    await openCenter(page, longHistory(240));
    await expect(rows(page)).toHaveCount(50);
    await page.getByRole('button', { name: 'Daha fazla göster' }).click();
    await expect(rows(page)).toHaveCount(100);
    const queries = (await callsOf(page)).filter((c) => c.cmd === 'notification_center');
    expect(queries.every((q) => (q.args as { query: { limit: number } }).query.limit <= 500)).toBe(
      true,
    );
  });

  test('opening a session from a row replaces the history, never two drawers', async ({ page }) => {
    await openCenter(page);
    await page.getByRole('button', { name: 'Ayrıntıyı aç: klauvie' }).first().click();
    await expect(page.getByRole('complementary', { name: 'klauvie' })).toBeVisible();
    await expect(drawer(page)).toHaveCount(0);
    await expect(page.getByRole('complementary')).toHaveCount(1);
    // And the other way round: the bell takes the panel back from the session.
    await tab(page).click();
    await expect(drawer(page)).toBeVisible();
    await expect(page.getByRole('complementary')).toHaveCount(1);
    await nav(page).getByRole('button', { name: 'Ayarlar' }).click();
    await expect(page.getByRole('complementary')).toHaveCount(0);
    await nav(page)
      .getByRole('button', { name: /^Oturumlar/ })
      .click();
    await expect(page.getByRole('complementary')).toHaveCount(0);
  });

  test('works from the keyboard: Esc cancels the dialog and focus returns', async ({ page }) => {
    await openCenter(page);
    const box = rows(page).first();
    await box.focus();
    await page.keyboard.press('Space');
    const remove = page
      .getByRole('region', { name: 'Seçime uygulanacak işlemler' })
      .getByRole('button', { name: 'Sil' });
    await remove.focus();
    await page.keyboard.press('Enter');
    const dialog = page.getByRole('alertdialog');
    await expect(dialog).toBeVisible();
    await page.keyboard.press('Tab');
    await page.keyboard.press('Tab');
    await expect(dialog.getByRole('button', { name: 'Vazgeç' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(remove).toBeFocused();
    expect(await commandsOf(page)).not.toContain('change_notifications');
  });

  for (const size of [
    { width: 1280, height: 800 },
    { width: 900, height: 700 },
    { width: 800, height: 600 },
  ]) {
    test(`fits ${size.width}px without horizontal overflow`, async ({ page }) => {
      await openCenter(page, centerHistory(), size);
      await rows(page).first().check();
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
    });
  }

  // Below the 800 px window minimum only the drawer's own content is held to fit.
  test('keeps the drawer content inside the panel at 480px', async ({ page }) => {
    await openCenter(page, centerHistory(), { width: 480, height: 700 });
    await rows(page).first().check();
    const fits = await drawer(page).evaluate((panel) => panel.scrollWidth <= panel.clientWidth);
    expect(fits).toBe(true);
    await expectNoAxeViolations(page);
  });
});

test.describe('Notification history in English', () => {
  test.use({ locale: 'en-US' });

  test('speaks English when the system language is English', async ({ page }) => {
    await open(page, setup());
    await page
      .locator('header.top')
      .getByRole('button', { name: /^Notifications/ })
      .click();
    await expect(page.getByRole('complementary', { name: 'Notifications' })).toBeVisible();
    await expect(page.getByRole('list', { name: 'Today' })).toBeVisible();
  });
});
