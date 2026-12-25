import { expect, test, type Page } from '@playwright/test';

import type { PopupView, UsageView } from '../src/api/types';
import { centerHistory, populated, trustView } from './fixtures';
import {
  expectNoAxeViolations,
  noHorizontalOverflow,
  open,
  openIntegrations,
  settleAnimations,
  withoutVie3d,
} from './helpers';
import { callsOf, emitEvent, installBackend } from './tauri-mock';

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** Every kind of row at once: normal, low, a period that ended, two accounts and a reason. */
function usage(): UsageView {
  const now = Date.now();
  const readAt = now - 12 * MINUTE;
  return {
    revision: '1',
    notices: true,
    providers: [
      {
        provider: 'claude',
        accounts: [
          {
            number: 1,
            readAt,
            windows: [
              { periodMinutes: 300, used: 1800, resetsAt: now + 84 * MINUTE, readAt },
              { periodMinutes: 10_080, used: 7600, resetsAt: now + 77 * HOUR, readAt },
            ],
          },
        ],
        gap: null,
      },
      {
        provider: 'codex',
        accounts: [
          {
            number: 1,
            readAt,
            windows: [
              { periodMinutes: 300, used: 9960, resetsAt: now + 20 * MINUTE, readAt },
              { periodMinutes: 10_080, used: 3600, resetsAt: null, readAt },
            ],
          },
          {
            number: 2,
            readAt: now - 26 * HOUR,
            windows: [
              {
                periodMinutes: 300,
                used: 4000,
                resetsAt: now - 22 * HOUR,
                readAt: now - 26 * HOUR,
              },
            ],
          },
        ],
        gap: 'failed',
      },
    ],
  };
}

const setup = (view: UsageView | undefined = usage()) => ({
  dashboard: populated(),
  trust: trustView(),
  history: centerHistory(),
  usage: view,
});
const limits = (page: Page) => page.getByRole('region', { name: /^Plan limit/ });

/** No text in the area is cut off or leaves its provider's box. */
async function expectNothingCut(page: Page) {
  const cut = await limits(page).evaluate((area) => {
    const box = area.getBoundingClientRect();
    return [...area.querySelectorAll('p, span, li')]
      .filter((el) => {
        const r = el.getBoundingClientRect();
        return r.right > box.right + 0.5 || el.scrollWidth > el.clientWidth + 1;
      })
      .filter((el) => getComputedStyle(el).display !== 'inline')
      .map((el) => el.textContent);
  });
  expect(cut).toEqual([]);
}

test.describe('Plan limits', () => {
  for (const [name, size] of Object.entries({
    wide: { width: 1280, height: 800 },
    medium: { width: 950, height: 1000 },
    smallest: { width: 720, height: 560 },
  })) {
    test(`fit the ${name} window in both languages`, async ({ page }, info) => {
      await open(page, setup(), size);
      for (const language of ['tr', 'en']) {
        await page.evaluate((l) => window.localStorage.setItem('klauvie.language', l), language);
        await page.reload();
        await expect(limits(page)).toBeVisible();
        await settleAnimations(page);
        await noHorizontalOverflow(page);
        await expectNothingCut(page);
        await expectNoAxeViolations(page);
        await page.screenshot({ path: info.outputPath(`${name}-${language}.png`) });
      }
    });
  }

  test('show nothing at all when no provider has anything to say', async ({ page }) => {
    await open(page, setup({ revision: '1', notices: true, providers: [] }));
    await expect(page.getByRole('article').first()).toBeVisible();
    await expect(limits(page)).toHaveCount(0);
  });

  test('a notice says what is left in a toast', async ({ page }) => {
    await open(page, setup());
    await expect(limits(page)).toBeVisible();
    await emitEvent(page, 'notice://live', {
      id: 'limit-5',
      priority: 'p2',
      kind: 'limitWarning',
      provider: 'codex',
      project: null,
      limit: {
        kind: 'limitWarning',
        provider: 'codex',
        account: null,
        periodMinutes: 300,
        used: 9150,
        resetsAt: null,
      },
      more: 0,
    });
    await expect(page.getByText('Codex limiti azalıyor. 5 saatlik limit: %8 kaldı')).toBeVisible();
  });

  test('a limit popup fits its window and opens only the app', async ({ page }, info) => {
    const popup: PopupView = {
      id: 'limit-5',
      priority: 'p2',
      kind: 'limitReached',
      provider: 'claude',
      project: null,
      limit: {
        kind: 'limitReached',
        provider: 'claude',
        account: 2,
        periodMinutes: 10_080,
        used: 10_000,
        resetsAt: Date.now() + 77 * HOUR,
      },
      more: 3,
    };
    await page.setViewportSize({ width: 556, height: 152 });
    await withoutVie3d(page);
    await installBackend(page, { ...setup(), popup });
    await page.goto('/popup.html');
    for (const language of ['tr', 'en']) {
      await page.evaluate((l) => window.localStorage.setItem('klauvie.language', l), language);
      await page.reload();
      const card = page.getByRole('region');
      await expect(card).toBeVisible();
      await settleAnimations(page);
      const over = await card.evaluate((el) => [
        el.scrollWidth - el.clientWidth,
        el.scrollHeight - el.clientHeight,
      ]);
      expect(over).toEqual([0, 0]);
      await expectNoAxeViolations(page);
      await page.screenshot({ path: info.outputPath(`popup-${language}.png`) });
    }
    await page.getByRole('button', { name: 'Open Klauvie' }).click();
    expect(await callsOf(page)).toContainEqual({ cmd: 'popup_open', args: { id: 'limit-5' } });
  });

  test('opening a limit popup shows the Sessions screen and no notification', async ({ page }) => {
    await open(page, setup());
    await openIntegrations(page);
    await expect(limits(page)).toHaveCount(0);
    await emitEvent(page, 'popup://open', 'limit-5');
    await expect(limits(page)).toBeVisible();
    await expect(page.getByRole('complementary', { name: 'Bildirimler' })).toHaveCount(0);
  });
});
