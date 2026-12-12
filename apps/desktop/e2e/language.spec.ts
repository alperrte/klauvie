import { expect, test, type Page } from '@playwright/test';

import { expectNoAxeViolations, noHorizontalOverflow, open } from './helpers';
import { populated, trustView } from './fixtures';
import { callsOf, type MockSetup } from './tauri-mock';

const setup = (): MockSetup => ({ dashboard: populated(), trust: trustView() });
const SIZES = [
  { width: 1280, height: 800 },
  { width: 1024, height: 700 },
  { width: 800, height: 600 },
];

async function html(page: Page) {
  return page.evaluate(() => document.documentElement.lang);
}

async function choose(page: Page, current: string, name: string) {
  await page.getByRole('button', { name: new RegExp(`^${current} `) }).click();
  await page.getByRole('option', { name }).click();
}

test.describe('Language: system default and fallback', () => {
  test('follows a Turkish system', async ({ page }) => {
    await open(page, setup());
    await expect(page.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    expect(await html(page)).toBe('tr');
  });

  test.describe('unsupported system language', () => {
    test.use({ locale: 'de-DE' });
    test('falls back to English', async ({ page }) => {
      await open(page, setup());
      await expect(page.getByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
      expect(await html(page)).toBe('en');
    });
  });

  test.describe('English system', () => {
    test.use({ locale: 'en-US' });
    test('follows it', async ({ page }) => {
      await open(page, setup());
      await expect(page.getByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
    });
  });
});

test.describe('Language: switching and persistence', () => {
  test('switches at once, keeps the choice after a reload and tells the tray', async ({ page }) => {
    await open(page, setup());
    await choose(page, 'Dil', 'English');
    await expect(page.getByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: /Waiting for you/ })).toBeVisible();
    expect(await html(page)).toBe('en');
    expect((await callsOf(page)).filter((c) => c.cmd === 'set_tray_language').at(-1)?.args).toEqual(
      { language: 'en' },
    );

    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
    expect(await html(page)).toBe('en');

    await choose(page, 'Language', 'Türkçe');
    await expect(page.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    expect(await html(page)).toBe('tr');
  });

  test('the "System" choice follows the system again', async ({ page }) => {
    await open(page, setup());
    await choose(page, 'Dil', 'English');
    await choose(page, 'Language', 'System');
    await expect(page.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
  });
});

test.describe('English layout', () => {
  test.use({ locale: 'en-US' });

  for (const size of SIZES) {
    test(`${size.width}px: Dashboard, drawer and Integrations fit, with no a11y violations`, async ({
      page,
    }, testInfo) => {
      await open(page, setup(), size);
      await expect(page.getByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
      await page.screenshot({ path: testInfo.outputPath(`en-dashboard-${size.width}.png`) });

      await page.getByRole('button', { name: 'klauvie', exact: true }).click();
      await expect(page.getByRole('complementary', { name: 'klauvie' })).toBeVisible();
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
      await page.screenshot({ path: testInfo.outputPath(`en-drawer-${size.width}.png`) });

      await page.keyboard.press('Escape');
      await page.getByRole('button', { name: /^Integrations/ }).click();
      await expect(page.getByRole('heading', { level: 1, name: 'Integrations' })).toBeVisible();
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
      await page.screenshot({ path: testInfo.outputPath(`en-integrations-${size.width}.png`) });
    });
  }
});
