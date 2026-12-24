import { expect, test, type Page } from '@playwright/test';

import { environmentView, populated, trustView } from './fixtures';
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
  tr: { start: 'Başlayalım', next: /^(Devam et|Şimdilik geç)$/, settings: 'Ayarlar' },
  en: { start: "Let's go", next: /^(Continue|Skip for now)$/, settings: 'Settings' },
} as const;
const STEPS = 7;

/** Text that is cut without an ellipsis, and controls that lie under something else. */
const layoutFaults = (page: Page) =>
  page.evaluate(() => {
    const faults: string[] = [];
    const name = (el: Element) =>
      `${el.tagName}.${String(el.className)} "${(el.textContent ?? '').trim().slice(0, 40)}"`;
    const shown = (el: Element) => {
      const { width, height } = el.getBoundingClientRect();
      // Text for screen readers only is one pixel large.
      return width > 1 && height > 1 && el.checkVisibility({ opacityProperty: true });
    };
    for (const el of document.querySelectorAll('body *')) {
      const text = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim());
      if (!text || !shown(el)) continue;
      const style = getComputedStyle(el);
      const cuts = /hidden|clip/.test(style.overflowX) && style.textOverflow !== 'ellipsis';
      if (cuts && el.scrollWidth > el.clientWidth + 1) faults.push(`cut: ${name(el)}`);
    }
    for (const el of document.querySelectorAll('button, input, [role="button"]')) {
      if (!shown(el)) continue;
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
  }
}
