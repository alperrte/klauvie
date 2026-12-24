import { expect, test, type Page } from '@playwright/test';

import {
  expectNoAxeViolations,
  noHorizontalOverflow,
  open,
  openIntegrations,
  withoutVie3d,
} from './helpers';
import { populated, richContent, trustView } from './fixtures';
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

/** The language picker lives on the Settings screen (KL-014G.2 §26); Back returns to Sessions. */
async function choose(page: Page, name: string) {
  await page
    .getByRole('navigation')
    .getByRole('button', { name: /^(Ayarlar|Settings)$/ })
    .click();
  await page.getByRole('button', { name: /^(Dil|Language) / }).click();
  await page.getByRole('option', { name }).click();
  await page.getByRole('button', { name: /^(Geri|Back)$/ }).click();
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
    await withoutVie3d(page);
    await open(page, setup());
    await choose(page, 'English');
    await expect(page.getByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: /^Open sessions/ })).toBeVisible();
    expect(await html(page)).toBe('en');
    expect((await callsOf(page)).filter((c) => c.cmd === 'set_tray_language').at(-1)?.args).toEqual(
      { language: 'en' },
    );

    await page.reload();
    await expect(page.getByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
    expect(await html(page)).toBe('en');

    await choose(page, 'Türkçe');
    await expect(page.getByRole('heading', { level: 1, name: 'Oturumlar' })).toBeVisible();
    expect(await html(page)).toBe('tr');
  });

  test('the "System" choice follows the system again', async ({ page }) => {
    await open(page, setup());
    await choose(page, 'English');
    await choose(page, 'System');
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
      await openIntegrations(page);
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
      await page.screenshot({ path: testInfo.outputPath(`en-integrations-${size.width}.png`) });
    });
  }
});

test.describe('English layout with the longest notification content (KL-010)', () => {
  test.use({ locale: 'en-US' });

  for (const size of SIZES) {
    test(`${size.width}px: notes clamp, the drawer wraps, nothing overflows`, async ({
      page,
    }, testInfo) => {
      await open(page, { dashboard: richContent(), trust: trustView() }, size);
      await expect(page.getByRole('heading', { level: 1, name: 'Sessions' })).toBeVisible();
      const notes = page.getByRole('list', { name: /Vie's notes/ }).getByRole('button');
      await expect(notes).toHaveCount(2);
      for (const note of await notes.all()) {
        // A clamped preview keeps the note inside its column.
        const box = await note.boundingBox();
        expect(box?.width ?? 0).toBeLessThanOrEqual(190);
        expect(box?.height ?? 0).toBeLessThanOrEqual(240);
      }
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
      await page.screenshot({ path: testInfo.outputPath(`en-content-desk-${size.width}.png`) });

      await page.getByRole('button', { name: 'klauvie', exact: true }).click();
      const drawer = page.getByRole('complementary', { name: 'klauvie' });
      const content = drawer.getByRole('region', { name: '4 questions waiting for your answer' });
      await expect(content).toBeVisible();
      await expect(content.getByRole('list', { name: 'Options' })).toHaveCount(4);
      await expect(content.getByText('More than one can be chosen')).toHaveCount(2);
      await expect(content.getByText(/^Shortened\./)).toBeVisible();
      // Read-only: the one control copies the text, nothing answers the question.
      await expect(content.getByRole('button')).toHaveCount(1);
      await expect(content.getByRole('button', { name: 'Copy' })).toBeVisible();
      const fits = await content.evaluate((el) => el.scrollWidth <= el.clientWidth);
      expect(fits).toBe(true);
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
      await page.screenshot({
        path: testInfo.outputPath(`en-content-drawer-${size.width}.png`),
        fullPage: true,
      });

      await page.keyboard.press('Escape');
      await page.getByRole('button', { name: 'notlar-api', exact: true }).click();
      const permit = page.getByRole('complementary', { name: 'notlar-api' });
      const summary = permit.getByRole('region', { name: 'Permission it is waiting for' });
      await expect(summary.getByText('Run a command')).toBeVisible();
      expect(await summary.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
    });
  }
});
