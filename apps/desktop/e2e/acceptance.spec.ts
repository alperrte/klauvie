import { expect, test, type Page } from '@playwright/test';

import { centerHistory, environmentView, populated, trustView } from './fixtures';
import {
  expectNoAxeViolations,
  noHorizontalOverflow,
  open,
  settleAnimations,
  withoutVie3d,
} from './helpers';

/** Every screen of the first setup and of Settings, at the supported sizes, in both languages. */
const SIZES = [
  { width: 800, height: 600 },
  { width: 1024, height: 700 },
  { width: 1280, height: 800 },
  { width: 1920, height: 1080 },
];
const LANGUAGES = {
  tr: {
    start: 'Başlayalım',
    next: /^(Devam et|Şimdilik geç)$/,
    settings: 'Ayarlar',
    bell: /^Bildirimler/,
    history: 'Geçmiş oturumlar',
  },
  en: {
    start: "Let's go",
    next: /^(Continue|Skip for now)$/,
    settings: 'Settings',
    bell: /^Notifications/,
    history: 'Session history',
  },
} as const;
const STEPS = 7;
const LONG_NAME = 'a-very-long-project-name-that-has-no-space-to-wrap-at'.repeat(3);

/** The same data with every project named {@link LONG_NAME}. */
const withLongNames = <T>(data: T): T =>
  JSON.parse(JSON.stringify(data), (key, value: unknown) =>
    key === 'projectName' ? LONG_NAME : value,
  ) as T;

/** Text cut without an ellipsis, areas that scroll sideways, and controls under something else. */
const layoutFaults = (page: Page) =>
  page.evaluate(() => {
    // On a narrow window the open panel lies over the page, whose controls are then out of reach.
    const panel = document.querySelector('.drawer');
    const overlay = panel && ['fixed', 'absolute'].includes(getComputedStyle(panel).position);
    const faults: string[] = [];
    const name = (el: Element) =>
      `${el.tagName}.${String(el.className)} "${(el.textContent ?? '').trim().slice(0, 40)}"`;
    const shown = (el: Element) => {
      const { width, height } = el.getBoundingClientRect();
      // Text for screen readers only is one pixel large.
      return width > 1 && height > 1 && el.checkVisibility({ opacityProperty: true });
    };
    for (const el of document.querySelectorAll('body *')) {
      const scrolls = /auto|scroll/.test(getComputedStyle(el).overflowX);
      if (scrolls && shown(el) && el.scrollWidth > el.clientWidth + 1)
        faults.push(`scrolls sideways: ${name(el)}`);
      const text = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim());
      if (!text || !shown(el)) continue;
      const style = getComputedStyle(el);
      const cuts = /hidden|clip/.test(style.overflowX) && style.textOverflow !== 'ellipsis';
      if (cuts && el.scrollWidth > el.clientWidth + 1) faults.push(`cut: ${name(el)}`);
    }
    for (const el of document.querySelectorAll('button, input, [role="button"]')) {
      if (!shown(el) || (overlay && !panel.contains(el))) continue;
      el.scrollIntoView({ block: 'center' });
      const box = el.getBoundingClientRect();
      const top = document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
      const own = top && (el.contains(top) || top.closest('label')?.contains(el));
      if (!own) faults.push(`covered: ${name(el)} by ${top ? name(top) : 'nothing'}`);
    }
    return faults;
  });

async function fits(page: Page, axe: boolean) {
  await settleAnimations(page);
  await noHorizontalOverflow(page);
  expect(await layoutFaults(page)).toEqual([]);
  // The narrowest size is the one that wraps most; colours are the same at every size.
  if (axe) await expectNoAxeViolations(page);
}

for (const [language, words] of Object.entries(LANGUAGES)) {
  for (const size of SIZES) {
    const axe = size.width === 800;
    const shot = (name: string) => `${language}-${name}-${size.width}.png`;

    test(`${language} ${size.width}px: the first setup fits on every screen`, async ({
      page,
    }, testInfo) => {
      await withoutVie3d(page);
      await page.addInitScript((l) => localStorage.setItem('klauvie.language', l), language);
      await open(
        page,
        {
          dashboard: populated(),
          trust: trustView(),
          environment: environmentView(),
          onboarding: { status: 'inProgress', step: 'welcome', skipped: [], newerAvailable: false },
        },
        size,
      );
      for (let step = 1; step <= STEPS; step += 1) {
        await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
        await fits(page, axe);
        await page.screenshot({ path: testInfo.outputPath(shot(`setup-${step}`)) });
        if (step === STEPS) break;
        const before = await page.getByRole('heading', { level: 1 }).textContent();
        const next = page.getByRole('button', { name: step === 1 ? words.start : words.next });
        await next.last().click();
        await expect(page.getByRole('heading', { level: 1 })).not.toHaveText(before ?? '');
      }
    });

    test(`${language} ${size.width}px: every section of Settings fits`, async ({
      page,
    }, testInfo) => {
      await withoutVie3d(page);
      await page.addInitScript((l) => localStorage.setItem('klauvie.language', l), language);
      await open(
        page,
        { dashboard: populated(), trust: trustView(), environment: environmentView() },
        size,
      );
      await page.getByRole('button', { name: words.settings, exact: true }).click();
      const sections = page
        .getByRole('navigation', { name: /^(Ayar bölümleri|Settings sections)$/ })
        .getByRole('button');
      await expect(sections).toHaveCount(6);
      for (const [index, section] of (await sections.all()).entries()) {
        await section.click();
        await expect(section).toHaveAttribute('aria-current', /.+/);
        await fits(page, axe);
        await page.screenshot({ path: testInfo.outputPath(shot(`settings-${index + 1}`)) });
      }
    });

    test(`${language} ${size.width}px: long project names fit on every session screen`, async ({
      page,
    }, testInfo) => {
      await withoutVie3d(page);
      await page.addInitScript((l) => localStorage.setItem('klauvie.language', l), language);
      await open(
        page,
        {
          dashboard: withLongNames(populated()),
          history: withLongNames(centerHistory()),
          trust: trustView(),
        },
        size,
      );
      const check = async (screen: string) => {
        await fits(page, false);
        await page.screenshot({ path: testInfo.outputPath(shot(`long-${screen}`)) });
      };
      await expect(page.locator('.pgroup-title').first()).toBeVisible();
      await check('sessions');
      await page.locator('.card-open').first().click();
      await expect(page.getByRole('complementary').last()).toBeVisible();
      await check('session');
      await page.getByRole('button', { name: words.bell }).click();
      await expect(page.locator('.crow').first()).toBeVisible();
      await check('notifications');
      await page.getByRole('button', { name: words.history, exact: true }).click();
      await expect(page.getByRole('heading', { level: 1, name: words.history })).toBeVisible();
      await check('history');
    });
  }
}

test('About asks GitHub only when the button is pressed and shows the answer', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await withoutVie3d(page);
  await open(page, { dashboard: populated(), trust: trustView() });
  await page.getByRole('button', { name: LANGUAGES.tr.settings, exact: true }).click();
  await page.getByRole('button', { name: 'Hakkında', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Klauvie', exact: true })).toBeVisible();
  await expect(page.getByText('Henüz kontrol edilmedi.')).toBeVisible();
  await page.getByRole('button', { name: 'Güncellemeleri kontrol et' }).click();
  await expect(page.getByText('Klauvie’nin henüz yayınlanmış bir sürümü yok.')).toBeVisible();
  await expect(page.getByText(/^Son kontrol: /)).toBeVisible();
  await expectNoAxeViolations(page);
});
