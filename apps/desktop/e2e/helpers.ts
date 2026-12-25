import { createRequire } from 'node:module';

import { expect, type Locator, type Page } from '@playwright/test';

import { installBackend, type MockSetup } from './tauri-mock';

const require = createRequire(import.meta.url);

/** Opens the main window. Without Vie's 3D model, unless the test is about it. */
export async function open(
  page: Page,
  setup: MockSetup,
  size = { width: 1280, height: 800 },
  { threeD } = { threeD: false },
) {
  await page.setViewportSize(size);
  if (!threeD) await withoutVie3d(page);
  await installBackend(page, setup);
  await page.goto('/');
}

/** Integrations is a section of the Settings screen (KL-015D). Works in both languages. */
export async function openIntegrations(page: Page) {
  await page
    .getByRole('navigation', { name: /^(Ana gezinme|Main navigation)$/ })
    .getByRole('button', { name: /^(Ayarlar|Settings)$/ })
    .click();
  await page
    .getByRole('navigation', { name: /^(Ayar bölümleri|Settings sections)$/ })
    .getByRole('button', { name: /^(Entegrasyonlar|Integrations)$/ })
    .click();
  await expect(
    page.getByRole('heading', { level: 2, name: /^(Entegrasyonlar|Integrations)$/ }),
  ).toBeVisible();
}

/**
 * For every test that looks at something else than Vie. A machine without a GPU (CI) compiles the
 * model's shaders on the page's own thread and holds it for seconds: the pointer, timers and the
 * popup's panel all wait. A real machine without a GPU shows the still picture at once instead.
 */
export async function withoutVie3d(page: Page) {
  await page.addInitScript(() => {
    const key = 'klauvie.vie.settings';
    // What the test itself changed before a reload stays.
    if (!localStorage.getItem(key)) localStorage.setItem(key, JSON.stringify({ threeD: false }));
  });
}

/**
 * Waits for the entrance animations that are running (a panel sliding in, notes fading in). A
 * colour measured halfway through a fade is not the colour the user reads. Looping animations
 * never finish, so they are left alone.
 */
export async function settleAnimations(page: Page) {
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((a) => Number.isFinite(a.effect?.getComputedTiming().endTime ?? Infinity))
        .map((a) => a.finished.catch(() => null)),
    ),
  );
}

/** Runs axe-core inside the page (real layout, so colour contrast is measured too). */
export async function expectNoAxeViolations(page: Page) {
  await settleAnimations(page);
  await page.addScriptTag({ path: require.resolve('axe-core/axe.min.js') });
  const violations = await page.evaluate(async () => {
    const axe = (
      window as unknown as {
        axe: {
          run: (
            c: Document,
            o: unknown,
          ) => Promise<{ violations: { id: string; nodes: { target: unknown[] }[] }[] }>;
        };
      }
    ).axe;
    const result = await axe.run(document, {});
    return result.violations.map(
      (v) => `${v.id}: ${v.nodes.map((n) => String(n.target)).join(' | ')}`,
    );
  });
  expect(violations).toEqual([]);
}

export async function noHorizontalOverflow(page: Page) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
}

/**
 * The end of that work. It may take most of a test's own time limit, so a 3D test waits for the
 * model here and not for a guessed moment.
 */
export async function vieLoaded(stage: Locator) {
  await expect(stage).not.toHaveAttribute('data-vie-phase', 'loading', { timeout: 15_000 });
}
