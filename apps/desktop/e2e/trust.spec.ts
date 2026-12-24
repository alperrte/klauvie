import { expect, test } from '@playwright/test';

import { environmentView, trustView } from './fixtures';
import { expectNoAxeViolations, noHorizontalOverflow, open } from './helpers';
import { callsOf, type MockSetup } from './tauri-mock';
import { dashboard } from '../src/test/factories';

const setup = (): MockSetup => ({
  dashboard: dashboard(),
  trust: trustView(),
  environment: environmentView(),
});

test.describe('PanelTrust', () => {
  test('approval needs a verified check and a deliberate choice', async ({ page }) => {
    await open(page, setup());
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    const claude = page.getByRole('article', { name: 'Claude Code' });
    await expect(claude.getByText('Durum belirlenemedi')).toBeVisible();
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

  test('a connected approval can add a new event, which starts unselected', async ({
    page,
  }, testInfo) => {
    const base = setup();
    const candidate = base.trust.candidates[0]!;
    candidate.health = 'verified';
    candidate.liveVerified = true;
    candidate.status = 'connected';
    candidate.trusted = true;
    candidate.capabilities.push({ capability: 'subagents', vsCodePanel: true, cli: false });
    base.trust.records = [
      {
        provider: 'claude',
        configurationId: 'cfg-user',
        scope: 'user',
        surface: 'vsCodePanel',
        directory: candidate.directory,
        approvedAt: 0,
        contractVersion: 2,
        validity: 'valid',
        status: 'connected',
        selected: ['stop', 'claudePermissionRequest'],
        active: ['stop', 'claudePermissionRequest'],
        withdrawn: [],
      },
    ];
    await open(page, base, { width: 800, height: 600 });
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    await expect(page.getByText(/^İzlemediğin olaylar: Alt ajanların/)).toBeVisible();
    await page.getByRole('button', { name: 'İzinleri değiştir…' }).click();
    const form = page.getByRole('form', { name: 'Bağlantıyı onayla' });
    await expect(form.getByRole('checkbox', { name: 'İzin istekleri' })).toBeChecked();
    const added = form.getByRole('checkbox', { name: 'Alt ajanların başlaması ve bitmesi' });
    await expect(added).not.toBeChecked();
    await noHorizontalOverflow(page);
    await expectNoAxeViolations(page);
    await page.screenshot({ path: testInfo.outputPath('approval-update-800.png') });
    await added.click();
    await form.getByRole('button', { name: 'Onayı güncelle' }).click();
    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'approve_panel_trust')?.args).toMatchObject({
      approval: { capabilities: ['stop', 'claudePermissionRequest', 'subagents'] },
    });
  });

  test('removing a connection asks first, then takes out the hooks and the approval', async ({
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
    const confirm = page.getByRole('alertdialog', { name: 'Bağlantıyı kaldır' });
    await expect(confirm).toContainText('Klauvie’nin kendi kayıtları');
    await expectNoAxeViolations(page);
    expect((await callsOf(page)).map((c) => c.cmd)).not.toContain('apply_provider_setup');

    await confirm.getByRole('button', { name: 'Bağlantıyı kaldır' }).click();
    await expect(page.getByText('Bağlantı kaldırıldı.')).toBeVisible();
    await expect(page.getByText('Kurulmadı').first()).toBeVisible();
    const calls = await callsOf(page);
    expect(calls.find((c) => c.cmd === 'plan_provider_setup')?.args).toEqual({
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
      kind: 'removeHooks',
    });
    expect(calls.map((c) => c.cmd)).toContain('apply_provider_setup');
  });

  test('repairing a hook shows the exact change first', async ({ page }) => {
    const base = setup();
    base.trust.candidates[0]!.health = 'needsRepair';
    base.trust.candidates[0]!.status = 'problem';
    await open(page, base);
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    await page.getByRole('button', { name: 'Onar…' }).click();
    const dialog = page.getByRole('alertdialog', { name: 'Hook ayarlarını güncelle' });
    await dialog.getByRole('button', { name: 'Teknik ayrıntı' }).click();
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

  test('says what is installed and adds Klauvie Bridge after a question', async ({ page }) => {
    await open(page, setup(), { width: 800, height: 600 });
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    const bridge = page.getByRole('region', { name: 'Klauvie Bridge' });
    await expect(bridge).toBeVisible();
    await noHorizontalOverflow(page);
    await expectNoAxeViolations(page);
    await bridge.getByRole('button', { name: 'VS Code’a ekle…' }).click();
    const confirm = page.getByRole('alertdialog', { name: 'Klauvie Bridge’i VS Code’a ekle' });
    await expectNoAxeViolations(page);
    expect((await callsOf(page)).map((c) => c.cmd)).not.toContain('install_bridge');
    await confirm.getByRole('button', { name: 'Eklentiyi ekle' }).click();
    await expect(confirm).toHaveCount(0);
    expect((await callsOf(page)).find((c) => c.cmd === 'install_bridge')?.args).toEqual({
      editors: ['stable'],
    });
  });

  test('restarting the setup opens it and changes nothing else', async ({ page }) => {
    const base = setup();
    base.onboarding = {
      status: 'completed',
      step: 'celebration',
      skipped: [],
      newerAvailable: false,
    };
    await open(page, base);
    await page.getByRole('button', { name: 'Entegrasyonlar', exact: true }).click();
    const before = (await callsOf(page)).length;
    await page.getByRole('button', { name: 'Kurulumu yeniden başlat' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    const after = (await callsOf(page)).slice(before);
    expect(after.find((c) => c.cmd === 'change_onboarding')?.args).toEqual({
      change: { kind: 'restart' },
    });
    const writes = /^(approve|revoke|apply|install|set|clear|purge|delete)_/;
    expect(after.map((c) => c.cmd).filter((cmd) => writes.test(cmd))).toEqual([]);
  });
});
