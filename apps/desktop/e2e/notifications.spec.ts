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
    await expect(nav(page).getByRole('button')).toHaveCount(2);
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
    await expect(page.getByRole('list', { name: 'Bugün' })).toBeVisible();
    await expect(page.getByRole('list', { name: 'Dün' })).toBeVisible();
    await expect(rows(page)).toHaveCount(6);
    // The saved question and permission text are shown as received.
    await expect(page.getByText('Which storage should the cache use?').first()).toBeVisible();
    await expect(page.getByRole('radio', { name: 'Tümü, 6 bildirim' })).toBeChecked();
    await expect(page.getByRole('radio', { name: 'Okunmamış, 3 bildirim' })).toBeVisible();
  });

  test('has no accessibility violations', async ({ page }) => {
    await openCenter(page);
    await expectNoAxeViolations(page);
  });

  test('state tabs and filters narrow the list through the backend', async ({ page }) => {
    await openCenter(page);
    await drawer(page)
      .getByRole('radio', { name: /^Okunmamış/ })
      .click();
    await expect(rows(page)).toHaveCount(3);
    await drawer(page)
      .getByRole('radio', { name: /^Kapatılmış/ })
      .click();
    await expect(rows(page)).toHaveCount(1);
    await drawer(page).getByRole('radio', { name: /^Tümü/ }).click();
    await expect(rows(page)).toHaveCount(6);

    await drawer(page)
      .getByRole('button', { name: /^Sağlayıcı/ })
      .click();
    await page.getByRole('option', { name: 'Codex' }).click();
    await expect(rows(page)).toHaveCount(2);
    await page.getByRole('button', { name: 'Filtreleri temizle' }).click();
    await expect(rows(page)).toHaveCount(6);

    await drawer(page)
      .getByRole('button', { name: /^Proje/ })
      .click();
    await page.getByRole('option', { name: /eski-proje/ }).click();
    await expect(rows(page)).toHaveCount(1);
    await page.getByRole('button', { name: 'Filtreleri temizle' }).click();

    await drawer(page)
      .getByRole('button', { name: /^Tarih/ })
      .click();
    await page.getByRole('option', { name: 'Dün' }).click();
    await expect(rows(page)).toHaveCount(2);
  });

  test('searches project names', async ({ page }) => {
    await openCenter(page);
    await page.getByRole('searchbox', { name: 'Bildirimlerde ara' }).fill('notlar');
    await expect(rows(page)).toHaveCount(2);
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
    await expect(page.getByRole('article', { name: 'eski-proje' })).toBeVisible();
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
    await expect(rows(page)).toHaveCount(6);
    expect(await commandsOf(page)).not.toContain('change_notifications');

    await bar.getByRole('button', { name: 'Sil' }).click();
    await page.getByRole('button', { name: 'Kalıcı olarak sil' }).click();
    await expect(rows(page)).toHaveCount(4);
    await expect(tab(page)).toHaveAccessibleName(/^Bildirimler\s*, 1 okunmamış bildirim$/);
    const change = (await callsOf(page)).find((c) => c.cmd === 'change_notifications');
    expect(change?.args).toMatchObject({
      change: { action: 'delete', target: { kind: 'receipts' } },
    });
  });

  test('clearing the read ones names the whole history and keeps the rest', async ({ page }) => {
    await openCenter(page);
    await page.getByRole('button', { name: 'Tüm geçmiş işlemleri' }).click();
    await page.getByRole('menuitem', { name: /Okunmuş bildirimleri temizle/ }).click();
    const dialog = page.getByRole('alertdialog');
    await expect(dialog).toContainText('tüm geçmişe uygulanır');
    await expect(dialog).toContainText('2 okunmuş bildirimin');
    await dialog.getByRole('button', { name: 'Okunmuşları temizle' }).click();
    await expect(rows(page)).toHaveCount(4);
    // Unread and dismissed ones stay.
    await expect(tab(page)).toHaveAccessibleName(/^Bildirimler\s*, 3 okunmamış bildirim$/);
    await drawer(page)
      .getByRole('radio', { name: /^Kapatılmış/ })
      .click();
    await expect(rows(page)).toHaveCount(1);
  });

  test('reads a long history in controlled steps', async ({ page }) => {
    await openCenter(page, longHistory(120));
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
    await nav(page).getByRole('button', { name: 'Entegrasyonlar' }).click();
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
