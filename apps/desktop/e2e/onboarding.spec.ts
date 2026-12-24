import { expect, test, type Page, type ViewportSize } from '@playwright/test';

import type { EnvironmentView, OnboardingStep, OnboardingView } from '../src/api/types';
import { populated, trustView } from './fixtures';
import { expectNoAxeViolations, noHorizontalOverflow, open, withoutVie3d } from './helpers';
import { callsOf, emitEvent, type MockSetup } from './tauri-mock';

const environment: EnvironmentView = {
  claudeCode: 'found',
  claudeCodeExtension: 'found',
  codex: 'notFound',
  codexExtension: 'notFound',
  vsCode: 'found',
  bridge: 'missing',
  bridgeTargets: [{ editor: 'stable', state: 'missing' }],
  configurations: [
    { provider: 'claude', configurationId: 'cfg-user', scope: 'user', hooks: 'installed' },
  ],
  unreadable: [],
};

function setup(status: OnboardingView['status'], step: OnboardingStep = 'welcome'): MockSetup {
  return {
    dashboard: populated(),
    trust: trustView(),
    environment,
    onboarding: { status, step, skipped: [], newerAvailable: false },
  };
}

/** Opens a step with Claude Code picked and approved, and heard in this run only when `live`. */
async function openConnected(page: Page, live: boolean, step: OnboardingStep, size?: ViewportSize) {
  const initial = setup('inProgress', step);
  Object.assign(initial.trust.candidates[0]!, {
    trusted: true,
    status: 'connected',
    liveVerified: live,
  });
  await page.addInitScript(() =>
    localStorage.setItem('klauvie.onboarding.providers', '["claude"]'),
  );
  await open(page, initial, size);
}

const title = (page: Page, name: string | RegExp) =>
  expect(page.getByRole('heading', { level: 1, name })).toBeVisible();
const press = (page: Page, name: string) => page.getByRole('button', { name, exact: true }).click();
const dashboard = async (page: Page) => {
  await title(page, 'Oturumlar');
  await expect(page.locator('.onb')).toHaveCount(0);
};
/** The changes the page asked Rust to store. */
const changes = (page: Page) =>
  page.evaluate(() =>
    (window as unknown as { __calls: { cmd: string; args: { change: unknown } }[] }).__calls
      .filter(({ cmd }) => cmd === 'change_onboarding')
      .map(({ args }) => args.change),
  );

test('a new user goes through all seven screens, also over a restart', async ({ page }) => {
  await withoutVie3d(page);
  await open(page, setup('notStarted'));
  await press(page, 'Başlayalım');
  await title(page, 'Birbirimizi tanıyalım');
  await page.getByRole('textbox').fill('Deniz');
  await press(page, 'Devam et');
  await title(page, 'Çalışma ortamını keşfedelim');

  await page.reload();
  await title(page, 'Çalışma ortamını keşfedelim');
  await press(page, 'Devam et');
  await title(page, 'Bağlantıları hazırlayalım');
  await press(page, 'Geri');
  await title(page, 'Çalışma ortamını keşfedelim');
  await press(page, 'Devam et');
  await title(page, 'Bağlantıları hazırlayalım');
  // VS Code has no Klauvie Bridge, so this step is unfinished and can only be passed.
  await press(page, 'Şimdilik geç');
  await title(page, 'İzinler senin elinde');
  await press(page, 'Şimdilik geç');
  await title(page, 'Bağlantılarına bakalım');
  // Nothing has been verified, so nothing may look connected.
  await expect(page.getByText('Durum belirlenemedi').first()).toBeVisible();
  await expect(page.getByText('Bağlı', { exact: true })).toHaveCount(0);
  await press(page, 'Şimdilik geç');
  await title(page, 'Neredeyse hazırız, Deniz.');
  await press(page, 'Klauvie’yi aç');
  await dashboard(page);

  await page.reload();
  await dashboard(page);
});

for (const status of ['completed', 'skipped', 'notRequired'] as const) {
  test(`the setup never opens when it is ${status}`, async ({ page }) => {
    await open(page, setup(status));
    await dashboard(page);
    expect(await changes(page)).toEqual([]);
  });
}

test('skipping the setup is remembered', async ({ page }) => {
  await open(page, setup('interrupted', 'connections'));
  await title(page, 'Bağlantıları hazırlayalım');
  await press(page, 'Kurulumu atla');
  await dashboard(page);
  await page.reload();
  await dashboard(page);
});

test('a popup opened during the setup is shown once the setup is over', async ({ page }) => {
  await open(page, setup('interrupted', 'connections'));
  await title(page, 'Bağlantıları hazırlayalım');
  await emitEvent(page, 'popup://open', '999');
  await title(page, 'Bağlantıları hazırlayalım');
  await press(page, 'Kurulumu atla');
  await dashboard(page);
  await expect(page.getByRole('complementary', { name: 'Bildirimler' })).toBeVisible();
  await expect(page.getByText('Bu bildirim artık listede değil.')).toBeVisible();
});

test('an unreadable setup and an unsaved skip both lead to the Dashboard', async ({ page }) => {
  await open(page, { ...setup('notStarted'), failures: { onboarding: { kind: 'storage' } } });
  await dashboard(page);

  const unsaved = { change_onboarding: { kind: 'storage' } };
  await open(page, { ...setup('inProgress', 'preferences'), failures: unsaved });
  await press(page, 'Kurulumu atla');
  await dashboard(page);
});

test('connected and verified live are told apart up to the last screen', async ({ page }) => {
  await openConnected(page, false, 'verification');
  await expect(page.getByText('Bu açılışta henüz etkinlik gelmedi')).toBeVisible();
  await press(page, 'Yeniden kontrol et');
  await expect(page.getByText('Bu açılışta canlı doğrulandı')).toBeVisible();
  await press(page, 'Devam et');
  await title(page, /^Birlikte çalışmaya hazırız, .+!$/);
  await expect(page.getByText('Bağlantı canlı.')).toBeVisible();
});

test('a missing hook is added from the setup with the keyboard, and only after asking', async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem('klauvie.onboarding.providers', '["claude"]'),
  );
  const initial = setup('inProgress', 'connections');
  initial.environment = {
    ...environment,
    configurations: environment.configurations.map((item) => ({ ...item, hooks: 'absent' })),
  };
  await open(page, initial, { width: 800, height: 600 });
  const add = page.getByRole('button', { name: /^Hook’u ekle….*Claude Code hook’u$/ });
  const dialog = page.getByRole('alertdialog', { name: 'Hook ayarlarını güncelle' });
  const applied = async () =>
    (await callsOf(page)).filter(({ cmd }) => cmd === 'apply_provider_setup').length;

  await add.focus();
  await page.keyboard.press('Enter');
  await expect(dialog).toBeVisible();
  await noHorizontalOverflow(page);
  await expectNoAxeViolations(page);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(add).toBeFocused();
  expect(await applied()).toBe(0);

  await page.keyboard.press('Enter');
  await dialog.getByRole('button', { name: 'Dosyayı güncelle' }).press('Enter');
  await expect(dialog).toHaveCount(0);
  await expect(add).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Yeniden tara' })).toBeFocused();
  expect(await applied()).toBe(1);
  // The hook is in place; that alone never counts as a connection.
  await expect(page.getByText('Bağlı', { exact: true })).toHaveCount(0);
});

test('Klauvie Bridge is added from the setup, and only after asking', async ({ page }) => {
  await page.addInitScript(() =>
    localStorage.setItem('klauvie.onboarding.providers', '["claude"]'),
  );
  await open(page, setup('inProgress', 'connections'), { width: 800, height: 600 });
  const installed = async () =>
    (await callsOf(page)).filter(({ cmd }) => cmd === 'install_bridge').map(({ args }) => args);
  const add = page.getByRole('button', { name: /^VS Code’a ekle….*Klauvie Bridge$/ });
  const dialog = page.getByRole('alertdialog', { name: 'Klauvie Bridge’i VS Code’a ekle' });

  await add.click();
  await expect(dialog).toContainText('Visual Studio Code');
  await noHorizontalOverflow(page);
  await expectNoAxeViolations(page);
  await page.keyboard.press('Escape');
  await expect(add).toBeFocused();
  expect(await installed()).toEqual([]);

  await add.click();
  await dialog.getByRole('button', { name: 'Eklentiyi ekle' }).click();
  await expect(dialog).toHaveCount(0);
  expect(await installed()).toEqual([{ editors: ['stable'] }]);
  // Installed, but no VS Code window has answered.
  await expect(page.getByText(/^Kurulu\. VS Code’u açtığında bağlanır/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Yeniden tara' })).toBeFocused();
});

for (const [step, next] of [
  ['providerApproval', 'Neler izlenebilir?'],
  ['verification', 'Yeniden kontrol et'],
] as const) {
  test(`a verified tool is approved from ${step} with the keyboard`, async ({ page }) => {
    const initial = setup('inProgress', step);
    Object.assign(initial.trust.candidates[0]!, { status: 'approvalNeeded', liveVerified: true });
    await page.addInitScript(() =>
      localStorage.setItem('klauvie.onboarding.providers', '["claude"]'),
    );
    await open(page, initial, { width: 800, height: 600 });
    const choose = page.getByRole('button', { name: 'Claude Code için olayları seç…' });
    const dialog = page.getByRole('dialog', { name: 'Claude Code için Klauvie onayı' });
    const approve = dialog.getByRole('button', { name: 'Onayla' });
    const approvals = async () =>
      (await callsOf(page)).filter(({ cmd }) => cmd === 'approve_panel_trust').map((c) => c.args);

    await choose.press('Enter');
    await expect(dialog.getByRole('radio', { name: 'VS Code paneli' })).toBeFocused();
    await expect(dialog.getByRole('radio', { checked: true })).toHaveCount(0);
    await expect(approve).toHaveAttribute('aria-disabled', 'true');
    await page.keyboard.press('Escape');
    await expect(choose).toBeFocused();
    expect(await approvals()).toEqual([]);

    await page.keyboard.press('Enter');
    await page.keyboard.press('Space');
    await expect(dialog.getByRole('checkbox', { checked: true })).toHaveCount(0);
    await dialog.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }).press('Space');
    await noHorizontalOverflow(page);
    await expectNoAxeViolations(page);
    await approve.press('Enter');
    await expect(dialog).toHaveCount(0);
    await expect(choose).toHaveCount(0);
    await expect(page.getByRole('button', { name: next })).toBeFocused();
    expect(await approvals()).toEqual([
      {
        approval: {
          provider: 'claude',
          configurationId: 'cfg-user',
          surface: 'vsCodePanel',
          capabilities: ['stop'],
        },
      },
    ]);
  });
}

test('the keyboard is enough for the last two screens', async ({ page }) => {
  await openConnected(page, true, 'verification');
  for (const name of ['Devam et', 'Klauvie’yi aç']) {
    const button = page.getByRole('button', { name, exact: true });
    await expect(button).toBeEnabled();
    for (let i = 0; i < 8 && !(await button.evaluate((b) => b === document.activeElement)); i++) {
      await page.keyboard.press('Tab');
    }
    await expect(button).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('heading', { level: 1 })).not.toHaveText('Bağlantılarına bakalım');
  }
  await dashboard(page);
});

for (const size of [
  { width: 800, height: 600 },
  { width: 1280, height: 800 },
]) {
  for (const step of ['verification', 'celebration'] as const) {
    test(`${step} is accessible and fits at ${size.width}×${size.height}`, async ({ page }) => {
      await openConnected(page, true, step, size);
      await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
      await noHorizontalOverflow(page);
      await expectNoAxeViolations(page);
    });
  }
}
