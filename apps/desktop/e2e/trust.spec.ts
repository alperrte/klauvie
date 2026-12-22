import { expect, test } from '@playwright/test';

import { trustView } from './fixtures';
import { expectNoAxeViolations, open } from './helpers';
import { callsOf, type MockSetup } from './tauri-mock';
import { dashboard } from '../src/test/factories';

const setup = (): MockSetup => ({ dashboard: dashboard(), trust: trustView() });

test.describe('PanelTrust', () => {
  test('approval needs a verified check and a deliberate choice', async ({ page }) => {
    await open(page, setup());
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    const claude = page.getByRole('article', { name: 'Claude Code' });
    await expect(claude.getByText('Bağlı değil')).toBeVisible();
    await expect(page.getByRole('article', { name: 'Codex' })).toBeVisible();
    await expect(page.getByRole('form')).toHaveCount(0);

    await page.getByRole('button', { name: 'Bağlantıyı kontrol et' }).click();
    await page.getByRole('button', { name: 'Bağlan…' }).click();
    const form = page.getByRole('form', { name: 'Bağlantıyı onayla' });
    await expect(form).toBeVisible();
    await expect(form.getByRole('button', { name: 'Onayla' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );

    await form.getByRole('radio', { name: 'VS Code paneli' }).click();
    for (const box of await form.getByRole('checkbox').all()) await expect(box).not.toBeChecked();
    await expect(form.getByRole('button', { name: 'Onayla' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );
    await expectNoAxeViolations(page);
  });

  test('approve sends ids, surface and chosen events only', async ({ page }) => {
    await open(page, setup());
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    await page.getByRole('button', { name: 'Bağlantıyı kontrol et' }).click();
    await page.getByRole('button', { name: 'Bağlan…' }).click();
    const form = page.getByRole('form', { name: 'Bağlantıyı onayla' });
    await form.getByRole('radio', { name: 'VS Code paneli' }).click();
    await form.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }).click();
    await form.getByRole('button', { name: 'Onayla' }).click();
    await expect(page.getByText('Bağlantı onaylandı.')).toBeVisible();

    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'approve_panel_trust')?.args).toEqual({
      approval: {
        provider: 'claude',
        configurationId: 'cfg-user',
        surface: 'vsCodePanel',
        capabilities: ['stop'],
      },
    });
    expect(JSON.stringify(calls)).not.toContain('.claude');
  });

  test('removing a connection asks first and states that hook files are untouched', async ({
    page,
  }) => {
    await open(page, setup());
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    await page.getByRole('button', { name: 'Bağlantıyı kontrol et' }).click();
    await page.getByRole('button', { name: 'Bağlan…' }).click();
    const form = page.getByRole('form', { name: 'Bağlantıyı onayla' });
    await form.getByRole('radio', { name: 'VS Code paneli' }).click();
    await form.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }).click();
    await form.getByRole('button', { name: 'Onayla' }).click();

    await expect(page.getByText('Bağlı', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Bağlantıyı kaldır…' }).click();
    const confirm = page.getByRole('group', { name: 'Bağlantıyı kaldır' });
    await expect(confirm).toContainText('Hook dosyalarına dokunulmaz.');
    expect((await callsOf(page)).map((c) => c.cmd)).not.toContain('revoke_panel_trust');

    await confirm.getByRole('button', { name: 'Bağlantıyı kaldır' }).click();
    await expect(page.getByText('Bağlantı kaldırıldı.')).toBeVisible();
    await expect(page.getByText('Onay gerekiyor')).toBeVisible();
    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'revoke_panel_trust')?.args).toEqual({
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
    });
  });

  test('repairing a hook shows the exact change first', async ({ page }) => {
    const base = setup();
    base.trust.candidates[0]!.health = 'needsRepair';
    await open(page, base);
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    await page.getByRole('button', { name: 'Onar…' }).click();
    const dialog = page.getByRole('alertdialog', { name: 'Hook ayarlarını güncelle' });
    await expect(dialog).toContainText('Eklenecek hook’lar: SubagentStart, SubagentStop');
    await expectNoAxeViolations(page);
    expect((await callsOf(page)).map((c) => c.cmd)).not.toContain('apply_provider_setup');
    await dialog.getByRole('button', { name: 'Dosyayı güncelle' }).click();
    await expect(page.getByText('Hook ayarları güncellendi.')).toBeVisible();
    await expect(dialog).toHaveCount(0);
    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'apply_provider_setup')?.args).toEqual({ planId: 1 });
  });

  test('a typed trust error keeps the form', async ({ page }) => {
    const base = setup();
    base.failures = { approve_panel_trust: { kind: 'trust', reason: 'healthNotVerified' } };
    await open(page, base);
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    await page.getByRole('button', { name: 'Bağlantıyı kontrol et' }).click();
    await page.getByRole('button', { name: 'Bağlan…' }).click();
    const form = page.getByRole('form', { name: 'Bağlantıyı onayla' });
    await form.getByRole('radio', { name: 'VS Code paneli' }).click();
    await form.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }).click();
    await form.getByRole('button', { name: 'Onayla' }).click();
    await expect(
      page.getByText('Önce bağlantıyı kontrol et. Onay için doğrulanmış bir kontrol gerekiyor.'),
    ).toBeVisible();
    await expect(form).toBeVisible();
  });
});
