import { expect, test, type Page } from '@playwright/test';

import type { InstallView } from '../src/api/types';
import { populated, trustView } from './fixtures';
import { commandsOf, emitEvent } from './tauri-mock';
import { expectNoAxeViolations, noHorizontalOverflow, open } from './helpers';

const MEGABYTE = 1_000_000;
const NOTES = Array.from(
  { length: 30 },
  (_, line) => `- Change ${line + 1}: <b>shown as it was written</b>, never as markup.`,
).join('\n');
const UPDATE = { kind: 'newer', version: '0.2.0-beta.10', prerelease: true, notes: NOTES } as const;

const WORDS = {
  tr: {
    locale: 'tr-TR',
    show: 'Güncellemeyi gör',
    offer: 'Klauvie 0.2.0-beta.10 güncellemesi',
    notes: 'Sürüm notları',
    download: 'Şimdi güncelle',
    progress: '12,5 MB / 48,2 MB',
    install: 'Yeniden başlat ve kur',
  },
  en: {
    locale: 'en-US',
    show: 'See the update',
    offer: 'Update to Klauvie 0.2.0-beta.10',
    notes: 'Release notes',
    download: 'Update now',
    progress: '12.5 MB of 48.2 MB',
    install: 'Restart and install',
  },
} as const;

const SIZES = [
  { width: 1280, height: 800 },
  { width: 900, height: 600 },
];

const installState = (page: Page, view: InstallView) => emitEvent(page, 'update://changed', view);

for (const [language, words] of Object.entries(WORDS)) {
  test.describe(language, () => {
    test.use({ locale: words.locale });

    for (const size of SIZES) {
      test(`from the notice to the installation at ${size.width}px`, async ({ page }) => {
        const look = async () => {
          await noHorizontalOverflow(page);
          await expectNoAxeViolations(page);
        };
        await page.clock.install();
        await open(page, { dashboard: populated(), trust: trustView(), update: UPDATE }, size);
        await expect(page.getByRole('navigation').first()).toBeVisible();
        expect(await commandsOf(page)).not.toContain('check_for_updates');
        await page.clock.runFor(10_000);
        await page.clock.resume();
        await expect(page.getByRole('button', { name: words.show })).toBeVisible();
        await look();

        await page.getByRole('button', { name: words.show }).click();
        const offer = page.getByRole('group', { name: words.offer });
        await expect(page.getByRole('button', { name: words.show })).toBeHidden();
        await offer.getByText(words.notes).click();
        await expect(offer.getByText('<b>shown as it was written</b>')).toBeVisible();
        await look();
        expect(await commandsOf(page)).not.toContain('download_update');

        await offer.getByRole('button', { name: words.download }).click();
        const version = UPDATE.version;
        await installState(page, {
          kind: 'downloading',
          version,
          received: 12.5 * MEGABYTE,
          total: 48.2 * MEGABYTE,
        });
        await expect(offer.getByText(words.progress)).toBeVisible();
        await look();

        await installState(page, { kind: 'ready', version });
        await expect(offer.getByRole('button', { name: words.install })).toBeVisible();
        await look();
        expect(await commandsOf(page)).not.toContain('install_update');
        await offer.getByRole('button', { name: words.install }).click();
        expect(await commandsOf(page)).toContain('install_update');
      });
    }
  });
}
