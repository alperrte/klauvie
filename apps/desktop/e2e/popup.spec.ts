import { expect, test, type Page } from '@playwright/test';

import type { PopupView } from '../src/api/types';
import { centerHistory, populated, trustView } from './fixtures';
import { expectNoAxeViolations, noHorizontalOverflow, open } from './helpers';
import { callsOf, commandsOf, emitEvent, installBackend, type MockSetup } from './tauri-mock';

// The popup window is 372x124 logical pixels (src-tauri/src/popup.rs).
const WINDOW = { width: 372, height: 124 };

const question: PopupView = {
  receipt: '11',
  priority: 'p1',
  kind: 'question',
  provider: 'claude',
  project: 'klauvie',
  more: 0,
};

const setup = (popup: PopupView | null): MockSetup => ({
  dashboard: populated(),
  trust: trustView(),
  history: centerHistory(),
  popup,
});

async function openPopup(page: Page, popup: PopupView | null) {
  await page.setViewportSize(WINDOW);
  await installBackend(page, setup(popup));
  await page.goto('/popup.html');
}

const card = (page: Page) => page.getByRole('region');

/** The card fills the window and nothing inside is cut off (the card clips its overflow). */
async function expectFits(page: Page) {
  // Measure after the slide-in: colours and boxes are final then.
  await card(page).evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)));
  const fit = await card(page).evaluate((el) => ({
    clippedX: el.scrollWidth - el.clientWidth,
    clippedY: el.scrollHeight - el.clientHeight,
    width: Math.round(el.getBoundingClientRect().width),
    height: Math.round(el.getBoundingClientRect().height),
  }));
  expect(fit.clippedX).toBeLessThanOrEqual(0);
  expect(fit.clippedY).toBeLessThanOrEqual(0);
  expect(fit.width).toBeLessThanOrEqual(WINDOW.width);
  expect(fit.height).toBeLessThanOrEqual(WINDOW.height);
}

test.describe('Desktop popup window', () => {
  test('shows the kind, provider and project the backend asks for, in Turkish', async ({
    page,
  }) => {
    await openPopup(page, { ...question, more: 2 });
    await expect(card(page)).toBeVisible();
    await expect(page.getByText('Claude Code bir soru soruyor')).toBeVisible();
    await expect(page.getByText('klauvie', { exact: true })).toBeVisible();
    await expect(page.getByText('+2 bildirim daha bekliyor')).toBeVisible();
    await expect(page.getByRole('alert')).toBeVisible();
  });

  test('never shows the question, options, command or any provider text', async ({ page }) => {
    await openPopup(page, question);
    await expect(card(page)).toBeVisible();
    const text = (await page.locator('body').innerText()).toLowerCase();
    // Those texts exist in the stored history behind the main window; the popup never loads them.
    expect(text).not.toContain('which storage');
    expect(text).not.toContain('npm');
    expect(await commandsOf(page)).toEqual(['popup_current']);
  });

  test('a review is a status and never says done', async ({ page }) => {
    await openPopup(page, {
      ...question,
      receipt: '12',
      priority: 'p2',
      kind: 'readyToReview',
      provider: 'codex',
      project: 'notlar-api',
    });
    await expect(page.getByText('Codex incelemeye hazır')).toBeVisible();
    await expect(page.getByRole('status')).toBeVisible();
    expect((await page.locator('body').innerText()).toLowerCase()).not.toMatch(
      /tamamland|bitti|başarı/,
    );
  });

  test('fits the window in Turkish and English with no overflow or violations', async ({
    page,
  }) => {
    await openPopup(page, {
      ...question,
      project: 'a-very-long-project-name-for-the-overflow-check',
      more: 12,
    });
    await expect(card(page)).toBeVisible();
    await noHorizontalOverflow(page);
    await expectFits(page);
    await expectNoAxeViolations(page);

    await page.evaluate(() => window.localStorage.setItem('klauvie.language', 'en'));
    await page.reload();
    await expect(page.getByText('Claude Code has a question')).toBeVisible();
    await expect(page.getByText('+12 more waiting')).toBeVisible();
    await noHorizontalOverflow(page);
    await expectFits(page);
    await expectNoAxeViolations(page);
  });

  test('a pushed update replaces the popup without a reload', async ({ page }) => {
    await openPopup(page, null);
    await expect(card(page)).toHaveCount(0);
    await emitEvent(page, 'popup://update', question);
    await expect(page.getByText('Claude Code bir soru soruyor')).toBeVisible();
    await emitEvent(page, 'popup://update', { ...question, receipt: '13', kind: 'permission' });
    await expect(page.getByText('Claude Code izin istiyor')).toBeVisible();
    // A payload outside the contract is ignored.
    await emitEvent(page, 'popup://update', { ...question, kind: 'done' });
    await expect(page.getByText('Claude Code izin istiyor')).toBeVisible();
  });

  test('buttons send the receipt only; hovering holds the timer', async ({ page }) => {
    await openPopup(page, question);
    await card(page).hover();
    await page.getByRole('button', { name: "Popup'ı kapat" }).click();
    await page.getByRole('button', { name: 'Bildirimi aç' }).click();
    const calls = (await callsOf(page)).filter((call) => call.cmd.startsWith('popup_'));
    expect(calls).toContainEqual({ cmd: 'popup_hold', args: { receipt: '11', held: true } });
    expect(calls).toContainEqual({ cmd: 'popup_close', args: { receipt: '11' } });
    expect(calls).toContainEqual({ cmd: 'popup_open', args: { receipt: '11' } });
    // Closing or opening a popup never marks anything in the stored history.
    const all = await commandsOf(page);
    expect(all).not.toContain('mark_read');
    expect(all).not.toContain('dismiss');
    expect(all).not.toContain('change_notifications');
  });

  test('reduced motion: a plain fade, no slide', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openPopup(page, question);
    await expect(card(page)).toBeVisible();
    const name = await card(page).evaluate((el) => getComputedStyle(el).animationName);
    expect(name).toBe('pop-fade');
  });

  test('normal motion: one short slide-in', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await openPopup(page, question);
    await expect(card(page)).toBeVisible();
    const style = await card(page).evaluate((el) => {
      const css = getComputedStyle(el);
      return {
        name: css.animationName,
        duration: css.animationDuration,
        count: css.animationIterationCount,
      };
    });
    expect(style).toEqual({ name: 'pop-in', duration: '0.18s', count: '1' });
  });
});

test.describe('Opening a popup in the main window', () => {
  const rowOf = (page: Page, receipt: string) => page.locator(`li[data-receipt="${receipt}"]`);

  const drawer = (page: Page) => page.getByRole('complementary', { name: 'Bildirimler' });

  test('opens the history drawer and expands the real notification', async ({ page }) => {
    await open(page, setup(null));
    await expect(page.getByRole('heading', { level: 1 }).first()).toBeVisible();
    await emitEvent(page, 'popup://open', '13');
    await expect(drawer(page)).toBeVisible();
    const row = rowOf(page, '13');
    await expect(row).toBeVisible();
    await expect(row.getByRole('button', { name: /^İçeriği gizle/ })).toHaveAttribute(
      'aria-expanded',
      'true',
    );
    // Opening is navigation only: nothing is read, dismissed or deleted.
    const all = await commandsOf(page);
    expect(all).not.toContain('mark_read');
    expect(all).not.toContain('dismiss');
    expect(all).not.toContain('change_notifications');
  });

  test('clears filters that would hide the notification', async ({ page }) => {
    await open(page, setup(null));
    await page
      .locator('header.top')
      .getByRole('button', { name: /^Bildirimler/ })
      .click();
    await drawer(page)
      .getByRole('radio', { name: /^Kapatılmış/ })
      .click();
    await expect(rowOf(page, '11')).toHaveCount(0);
    await emitEvent(page, 'popup://open', '11');
    await expect(rowOf(page, '11')).toBeVisible();
    await expect(drawer(page).getByRole('radio', { name: /^Tümü/ })).toBeChecked();
  });

  test('takes the panel from an open session and from the Integrations screen', async ({
    page,
  }) => {
    await open(page, setup(null));
    await page.getByRole('button', { name: 'klauvie', exact: true }).click();
    await expect(page.getByRole('complementary', { name: 'klauvie' })).toBeVisible();
    await emitEvent(page, 'popup://open', '13');
    await expect(drawer(page)).toBeVisible();
    await expect(page.getByRole('complementary')).toHaveCount(1);

    await page
      .getByRole('navigation', { name: 'Ana gezinme' })
      .getByRole('button', { name: 'Entegrasyonlar' })
      .click();
    await expect(page.getByRole('complementary')).toHaveCount(0);
    await emitEvent(page, 'popup://open', '11');
    await expect(drawer(page)).toBeVisible();
    await expect(rowOf(page, '11')).toBeVisible();
    await expect(page.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
  });

  test('says so when the notification is no longer there', async ({ page }) => {
    await open(page, setup(null));
    await emitEvent(page, 'popup://open', '999');
    await expect(drawer(page)).toBeVisible();
    await expect(page.getByText('Bu bildirim artık listede değil.')).toBeVisible();
  });
});
