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
    await expect(page.getByText('Kontrol edilmedi.')).toBeVisible();
    await expect(page.getByRole('form')).toHaveCount(0);

    await page.getByRole('button', { name: 'Bağlantıyı kontrol et' }).click();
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

  test('revoking asks first and states that hook files are untouched', async ({ page }) => {
    await open(page, setup());
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    await page.getByRole('button', { name: 'Bağlantıyı kontrol et' }).click();
    const form = page.getByRole('form', { name: 'Bağlantıyı onayla' });
    await form.getByRole('radio', { name: 'VS Code paneli' }).click();
    await form.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }).click();
    await form.getByRole('button', { name: 'Onayla' }).click();

    await page.getByRole('button', { name: 'Güveni geri al…' }).click();
    const confirm = page.getByRole('group', { name: 'Güveni geri al' });
    await expect(confirm).toContainText('Hook dosyalarına dokunulmaz.');
    expect((await callsOf(page)).map((c) => c.cmd)).not.toContain('revoke_panel_trust');

    await confirm.getByRole('button', { name: 'Güveni geri al' }).click();
    await expect(page.getByText('Henüz onaylı bağlantı yok.')).toBeVisible();
    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'revoke_panel_trust')?.args).toEqual({
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
    });
  });

  test('a typed trust error keeps the form', async ({ page }) => {
    const base = setup();
    base.failures = { approve_panel_trust: { kind: 'trust', reason: 'healthNotVerified' } };
    await open(page, base);
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    await page.getByRole('button', { name: 'Bağlantıyı kontrol et' }).click();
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
