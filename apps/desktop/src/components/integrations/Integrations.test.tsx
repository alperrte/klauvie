import { render, renderHook, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type {
  EnvironmentView,
  SetupPlanView,
  TrustCandidateView,
  TrustRecordView,
  TrustView,
} from '../../api/types';
import { expectNoAxeViolations } from '../../test/axe';
import { NOW } from '../../test/factories';
import { ToastProvider } from '../ui';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string, ...args: unknown[]) => {
    const lookup = LOOKUPS[command];
    return lookup ? Promise.resolve(lookup()) : invoke(command, ...args);
  },
}));

const { Integrations } = await import('./Integrations');
const { useTrust } = await import('./useTrust');

const DIRECTORY = 'C:\\Users\\dev\\.claude';

const ENVIRONMENT: EnvironmentView = {
  claudeCode: 'found',
  claudeCodeExtension: 'found',
  codex: 'notFound',
  codexExtension: 'notFound',
  vsCode: 'found',
  bridge: 'current',
  bridgeTargets: [],
  configurations: [],
  unreadable: [],
};
let environment: EnvironmentView;
let bridgeConnected: boolean;
const restartSetup = vi.fn<() => Promise<void>>();

/** What the screen looks up by itself; the tests answer and count the other commands. */
const LOOKUPS: Record<string, () => unknown> = {
  environment: () => environment,
  bridge_connected: () => bridgeConnected,
};

function candidate(overrides: Partial<TrustCandidateView> = {}): TrustCandidateView {
  return {
    provider: 'claude',
    configurationId: 'cfg-user',
    scope: 'user',
    directory: DIRECTORY,
    status: 'approvalNeeded',
    liveVerified: true,
    health: 'verified',
    providerReviewMayBeRequired: false,
    receiverAuthenticated: false,
    timeLimitOutdated: false,
    capabilities: [
      { capability: 'stop', vsCodePanel: true, cli: false },
      { capability: 'claudeWrite', vsCodePanel: true, cli: false },
      { capability: 'claudePermissionRequest', vsCodePanel: true, cli: false },
      { capability: 'claudeAskUserQuestion', vsCodePanel: true, cli: false },
    ],
    trusted: false,
    statusLine: null,
    limitsPlugin: null,
    ...overrides,
  };
}

function record(overrides: Partial<TrustRecordView> = {}): TrustRecordView {
  return {
    provider: 'claude',
    configurationId: 'cfg-user',
    scope: 'user',
    surface: 'vsCodePanel',
    directory: DIRECTORY,
    approvedAt: NOW,
    contractVersion: 2,
    validity: 'valid',
    status: 'connected',
    selected: ['stop'],
    active: ['stop'],
    withdrawn: [],
    ...overrides,
  };
}

function trust(overrides: Partial<TrustView> = {}): TrustView {
  return {
    contractVersion: 2,
    records: [],
    candidates: [candidate()],
    unreadable: [],
    loadFailed: false,
    claudeLimits: 'off',
    ...overrides,
  };
}

function Screen() {
  return <Integrations state={useTrust()} onRestartSetup={restartSetup} />;
}

function renderScreen(initial: TrustView) {
  invoke.mockResolvedValueOnce(initial);
  return render(
    <ToastProvider>
      <Screen />
    </ToastProvider>,
  );
}

async function openDetails(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByText('Gelişmiş ayrıntılar'));
}

async function openForm(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole('button', { name: 'Bağlan…' }));
  return screen.getByRole('form', { name: 'Bağlantıyı onayla' });
}

beforeEach(() => {
  invoke.mockReset();
  restartSetup.mockReset().mockResolvedValue();
  environment = ENVIRONMENT;
  bridgeConnected = true;
});

describe('Integrations', () => {
  it('offers approval only after a verified check, with nothing preselected', async () => {
    const user = userEvent.setup();
    const { baseElement } = renderScreen(trust());
    expect(await screen.findByText('Onay bekliyor')).toBeVisible();
    const form = await openForm(user);
    const approve = within(form).getByRole('button', { name: 'Onayla' });
    expect(approve).toHaveAttribute('aria-disabled', 'true');
    expect(within(form).queryAllByRole('checkbox')).toHaveLength(0);

    await user.click(within(form).getByRole('radio', { name: 'VS Code paneli' }));
    const boxes = within(form).getAllByRole('checkbox');
    expect(boxes).toHaveLength(4);
    for (const box of boxes) expect(box).not.toBeChecked();
    expect(approve).toHaveAttribute('aria-disabled', 'true');
    await expectNoAxeViolations(baseElement as HTMLElement);
  });

  it('lists capabilities the surface does not allow as not yet verified', async () => {
    const user = userEvent.setup();
    renderScreen(trust());
    await openForm(user);
    await user.click(screen.getByRole('radio', { name: 'CLI' }));
    expect(screen.queryAllByRole('checkbox')).toHaveLength(0);
    expect(
      screen.getByText('Bu yüzeyde henüz doğrulanmış bir olay yok; onay verilemez.'),
    ).toBeVisible();
    expect(
      within(screen.getByRole('list', { name: 'Henüz doğrulanmayanlar' })).getAllByRole('listitem'),
    ).toHaveLength(4);
  });

  it('clears the choice when the surface changes', async () => {
    const user = userEvent.setup();
    renderScreen(
      trust({
        candidates: [
          candidate({ capabilities: [{ capability: 'stop', vsCodePanel: true, cli: true }] }),
        ],
      }),
    );
    await openForm(user);
    await user.click(screen.getByRole('radio', { name: 'VS Code paneli' }));
    await user.click(screen.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }));
    await user.click(screen.getByRole('radio', { name: 'CLI' }));
    expect(screen.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' })).not.toBeChecked();
  });

  it('approves with ids, the declared surface and the chosen events only', async () => {
    const user = userEvent.setup();
    renderScreen(trust());
    await openForm(user);
    await user.click(screen.getByRole('radio', { name: 'VS Code paneli' }));
    await user.click(screen.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }));
    await user.click(screen.getByRole('checkbox', { name: 'İzin istekleri' }));
    invoke.mockResolvedValueOnce(
      trust({
        records: [record({ selected: ['stop', 'claudePermissionRequest'] })],
        candidates: [candidate({ status: 'connected', trusted: true })],
      }),
    );
    await user.click(screen.getByRole('button', { name: 'Onayla' }));

    expect(invoke).toHaveBeenLastCalledWith('approve_panel_trust', {
      approval: {
        provider: 'claude',
        configurationId: 'cfg-user',
        surface: 'vsCodePanel',
        capabilities: ['stop', 'claudePermissionRequest'],
      },
    });
    expect(JSON.stringify(invoke.mock.calls)).not.toContain('.claude');
    expect(await screen.findByText('Bağlantı onaylandı.')).toBeVisible();
    expect(screen.getByText('Bağlı')).toBeVisible();
    // The button that opened the dialog is gone; the new status is read out instead.
    await waitFor(() =>
      expect(screen.getByText(/izliyor/, { selector: '.intg-status' })).toHaveFocus(),
    );
    await openDetails(user);
    expect(screen.getByText('VS Code paneli (beyan)')).toBeVisible();
    // KL-014G.1: a successful approval closes the form, so the approved connection can be removed.
    expect(screen.queryByRole('form', { name: 'Bağlantıyı onayla' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Bağlantıyı kaldır…' })).toBeVisible();
  });

  it('does not offer approval before the check is verified', async () => {
    const user = userEvent.setup();
    renderScreen(
      trust({
        candidates: [
          candidate({ status: 'undetermined', liveVerified: false, health: 'notChecked' }),
        ],
      }),
    );
    const [claudeCard] = await screen.findAllByRole('article');
    expect(within(claudeCard!).getByText('Durum belirlenemedi')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Bağlan…' })).toBeNull();
    expect(screen.queryByRole('form')).toBeNull();
    invoke.mockResolvedValueOnce(
      trust({
        candidates: [
          candidate({ status: 'notInstalled', liveVerified: false, health: 'disconnected' }),
        ],
      }),
    );
    await user.click(screen.getByRole('button', { name: 'Bağlantıyı kontrol et' }));
    expect(invoke).toHaveBeenLastCalledWith('check_panel_trust', {
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
    });
    expect(await screen.findByText(/hook’u yok; Klauvie onu izlemiyor/)).toBeVisible();
    expect(within(screen.getAllByRole('article')[0]!).getByText('Kurulmadı')).toBeVisible();
    expect(screen.queryByRole('form')).toBeNull();
  });

  it('asks before removing a connection and explains what changes', async () => {
    const user = userEvent.setup();
    renderScreen(trust({ records: [record({ status: 'problem' })], candidates: [] }));
    await user.click(await screen.findByRole('button', { name: 'Bağlantıyı kaldır…' }));
    const confirm = screen.getByRole('alertdialog', { name: 'Bağlantıyı kaldır' });
    expect(confirm).toHaveTextContent(
      'yalnızca Klauvie’nin bu yapılandırmayı izleme onayını kaldırır',
    );
    expect(confirm).toHaveTextContent('geçmiş kayıtlar ve açık bildirimler kalır');
    expect(confirm).toHaveTextContent('Hook dosyalarına dokunulmaz.');
    expect(invoke).toHaveBeenCalledTimes(1);

    invoke.mockResolvedValueOnce(trust({ candidates: [] }));
    await user.click(within(confirm).getByRole('button', { name: 'Bağlantıyı kaldır' }));
    expect(invoke).toHaveBeenLastCalledWith('revoke_panel_trust', {
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
    });
    expect(await screen.findByText('Bağlantı kaldırıldı.')).toBeVisible();
    expect(
      screen.getByText('Bu bilgisayarda Claude Code yapılandırması bulunamadı.'),
    ).toBeVisible();
  });

  const removal: SetupPlanView = {
    planId: 3,
    kind: 'removeHooks',
    provider: 'claude',
    file: `${DIRECTORY}\\settings.json`,
    added: [],
    updated: [],
    removed: ['Stop', 'SessionEnd'],
    keepsBackup: true,
    providerReviewRequired: false,
    keepsOwnStatusLine: false,
  };

  it('takes its hooks out together with the approval, after one dialog', async () => {
    const user = userEvent.setup();
    const { baseElement } = renderScreen(
      trust({
        records: [record()],
        candidates: [candidate({ status: 'connected', trusted: true, statusLine: 'installed' })],
      }),
    );
    invoke.mockResolvedValueOnce(removal);
    await user.click(await screen.findByRole('button', { name: 'Bağlantıyı kaldır…' }));
    expect(invoke).toHaveBeenLastCalledWith('plan_provider_setup', {
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
      kind: 'removeHooks',
    });
    const dialog = await screen.findByRole('alertdialog', { name: 'Bağlantıyı kaldır' });
    expect(dialog).toHaveTextContent('izleme onayın geri alınır');
    expect(dialog).toHaveTextContent('Geçmiş kayıtlar ve açık bildirimler kalır');
    expect(dialog).toHaveTextContent('Plan limitleri açık kalır');
    expect(dialog).toHaveTextContent('Kaldırılacak hook’lar: Stop, SessionEnd');
    await expectNoAxeViolations(baseElement as HTMLElement);

    const gone = candidate({ status: 'notInstalled', liveVerified: false, health: 'disconnected' });
    invoke.mockResolvedValueOnce(trust({ candidates: [gone] }));
    await user.click(within(dialog).getByRole('button', { name: 'Bağlantıyı kaldır' }));
    expect(invoke).toHaveBeenLastCalledWith('apply_provider_setup', { planId: 3 });
    expect(await screen.findByText('Bağlantı kaldırıldı.')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Bağlantıyı kaldır…' })).toBeNull();
  });

  it('can still withdraw the approval where no hook can be taken out', async () => {
    const user = userEvent.setup();
    renderScreen(trust({ records: [record()], candidates: [candidate({ trusted: true })] }));
    invoke.mockRejectedValueOnce({ kind: 'setup', reason: 'nothingToChange' });
    await user.click(await screen.findByRole('button', { name: 'Bağlantıyı kaldır…' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Bağlantıyı kaldır' });
    expect(dialog).toHaveTextContent('Hook dosyalarına dokunulmaz.');
  });

  it('shows a typed trust error and keeps the screen', async () => {
    const user = userEvent.setup();
    renderScreen(trust());
    await openForm(user);
    await user.click(screen.getByRole('radio', { name: 'VS Code paneli' }));
    await user.click(screen.getByRole('checkbox', { name: 'Sorular' }));
    invoke.mockRejectedValueOnce({ kind: 'trust', reason: 'healthNotVerified' });
    invoke.mockResolvedValueOnce(trust());
    await user.click(screen.getByRole('button', { name: 'Onayla' }));
    expect(
      await screen.findByText(
        'Önce bağlantıyı kontrol et. Onay için doğrulanmış bir kontrol gerekiyor.',
      ),
    ).toBeVisible();
    expect(screen.getByRole('form', { name: 'Bağlantıyı onayla' })).toBeVisible();
  });

  const PLAN: SetupPlanView = {
    planId: 7,
    kind: 'repairHooks',
    provider: 'claude',
    file: `${DIRECTORY}\\settings.json`,
    added: ['SubagentStart', 'SessionEnd'],
    updated: ['Stop'],
    removed: [],
    keepsBackup: true,
    providerReviewRequired: false,
    keepsOwnStatusLine: false,
  };

  it('repairs a hook only after the dialog that names the change is confirmed', async () => {
    const user = userEvent.setup();
    const { baseElement } = renderScreen(
      trust({
        candidates: [candidate({ status: 'problem', liveVerified: false, health: 'needsRepair' })],
      }),
    );
    invoke.mockResolvedValueOnce(PLAN);
    await user.click(await screen.findByRole('button', { name: 'Onar…' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Hook ayarlarını güncelle' });
    expect(invoke).toHaveBeenLastCalledWith('plan_provider_setup', {
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
      kind: 'repairHooks',
    });
    expect(dialog).toHaveTextContent('settings.json');
    expect(dialog).toHaveTextContent('Eklenecek hook’lar: SubagentStart, SessionEnd');
    expect(dialog).toHaveTextContent('Yenilenecek hook’lar: Stop');
    expect(dialog).toHaveTextContent('Dosyanın yedeği aynı klasörde saklanır.');
    expect(dialog).not.toHaveTextContent('Codex');
    await expectNoAxeViolations(baseElement as HTMLElement);

    await user.click(within(dialog).getByRole('button', { name: 'Vazgeç' }));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(invoke).toHaveBeenCalledTimes(2);

    invoke.mockResolvedValueOnce({ ...PLAN, planId: 8 });
    await user.click(screen.getByRole('button', { name: 'Onar…' }));
    invoke.mockResolvedValueOnce(trust());
    await user.click(await screen.findByRole('button', { name: 'Dosyayı güncelle' }));
    expect(invoke).toHaveBeenLastCalledWith('apply_provider_setup', { planId: 8 });
    expect(await screen.findByText('Hook ayarları güncellendi.')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Onar…' })).toBeNull();
  });

  it('offers a longer hook time limit without calling a working connection broken', async () => {
    const user = userEvent.setup();
    const entry = { provider: 'codex', configurationId: 'cfg-codex' } as const;
    renderScreen(
      trust({
        records: [record(entry)],
        candidates: [
          candidate({
            ...entry,
            status: 'connected',
            liveVerified: false,
            health: 'configured',
            receiverAuthenticated: true,
            timeLimitOutdated: true,
            trusted: true,
          }),
        ],
      }),
    );
    expect(await screen.findByText(/eski süre sınırıyla çalışıyor/)).toBeVisible();
    expect(screen.queryByText('Bağlantı sorunu')).toBeNull();
    expect(screen.queryByText('Onarılmalı.')).toBeNull();
    invoke.mockResolvedValueOnce({ ...PLAN, provider: 'codex', added: [] });
    await user.click(screen.getByRole('button', { name: 'Süreyi yenile…' }));
    expect(invoke).toHaveBeenLastCalledWith('plan_provider_setup', {
      configuration: entry,
      kind: 'repairHooks',
    });
  });

  it('asks the Claude account for limits only after the user confirmed what that means', async () => {
    const user = userEvent.setup();
    const approved = (claudeLimits: TrustView['claudeLimits']) =>
      trust({
        records: [record()],
        candidates: [candidate({ status: 'connected', trusted: true, statusLine: 'notInstalled' })],
        claudeLimits,
      });
    const { baseElement } = renderScreen(approved('off'));
    const limits = await screen.findByRole('region', { name: 'Hesabından plan limitleri' });
    const before = invoke.mock.calls.length;
    await user.click(within(limits).getByRole('button', { name: 'Limitleri oku…' }));
    const dialog = await screen.findByRole('alertdialog', { name: 'Claude plan limitlerini oku' });
    expect(dialog).toHaveTextContent('Claude’a mesaj göndermez');
    expect(dialog).toHaveTextContent('en sık 5 dakikada bir');
    expect(dialog).toHaveTextContent('deneysel');
    await expectNoAxeViolations(baseElement as HTMLElement);
    expect(invoke.mock.calls.length, 'opening the dialog asks nothing').toBe(before);

    invoke.mockResolvedValueOnce(approved('on'));
    await user.click(within(dialog).getByRole('button', { name: 'Okumaya başla' }));
    expect(invoke).toHaveBeenLastCalledWith('set_claude_limits', { enabled: true });
    expect(await screen.findByText('Klauvie artık plan limitlerini okuyor.')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Terminal için kur…' })).toBeNull();

    invoke.mockResolvedValueOnce(approved('off'));
    await user.click(screen.getByRole('button', { name: 'Limitleri okumayı bırak' }));
    expect(invoke).toHaveBeenLastCalledWith('set_claude_limits', { enabled: false });
    expect(await screen.findByRole('button', { name: 'Limitleri oku…' })).toBeEnabled();
  });

  it('offers the plugin and the terminal in a build that cannot ask the account', async () => {
    renderScreen(
      trust({
        records: [record()],
        candidates: [
          candidate({
            status: 'connected',
            trusted: true,
            statusLine: 'notInstalled',
            limitsPlugin: 'notInstalled',
          }),
        ],
        claudeLimits: 'unavailable',
      }),
    );
    const plugin = await screen.findByRole('region', { name: /^Claude kullanım limitleri/ });
    expect(plugin).toHaveTextContent('Deneysel');
    expect(plugin).toHaveTextContent('VS Code’da da, terminalde de');
    expect(within(plugin).getByRole('button', { name: 'Limitleri aç…' })).toBeEnabled();
    await openDetails(userEvent.setup());
    const limits = screen.getByRole('region', { name: 'Terminalden plan limitleri' });
    expect(limits).toHaveTextContent('yalnızca terminal oturumlarında');
    expect(within(limits).getByRole('button', { name: 'Terminal için kur…' })).toBeEnabled();
    expect(screen.queryByRole('button', { name: 'Limitleri oku…' })).toBeNull();
  });

  it('offers the account only for the approved configuration of the user', async () => {
    renderScreen(
      trust({
        records: [record({ scope: 'project' })],
        candidates: [
          candidate({
            status: 'connected',
            trusted: true,
            scope: 'project',
            statusLine: 'notInstalled',
          }),
        ],
      }),
    );
    await openDetails(userEvent.setup());
    expect(screen.getByRole('button', { name: 'Terminal için kur…' })).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Limitleri oku…' })).toBeNull();
  });

  it('changes the status line only for an approved configuration and after confirmation', async () => {
    const user = userEvent.setup();
    const approved = (statusLine: TrustCandidateView['statusLine']) =>
      trust({
        records: [record()],
        candidates: [candidate({ status: 'connected', trusted: true, statusLine })],
      });
    const { baseElement } = renderScreen(approved('notInstalled'));
    await openDetails(user);
    const limits = screen.getByRole('region', { name: 'Terminalden plan limitleri' });
    expect(limits).toHaveTextContent('yalnızca terminal oturumlarında');
    invoke.mockResolvedValueOnce({
      ...PLAN,
      kind: 'installStatusLine',
      added: [],
      updated: [],
      keepsOwnStatusLine: true,
    });
    await user.click(within(limits).getByRole('button', { name: 'Terminal için kur…' }));
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Plan limitlerini terminalden oku',
    });
    expect(invoke).toHaveBeenLastCalledWith('plan_provider_setup', {
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
      kind: 'installStatusLine',
    });
    expect(dialog).toHaveTextContent('Kendi durum satırın çalışmaya devam eder');
    expect(dialog).not.toHaveTextContent('hook’lar:');
    await expectNoAxeViolations(baseElement as HTMLElement);
    invoke.mockResolvedValueOnce(approved('installed'));
    await user.click(within(dialog).getByRole('button', { name: 'Dosyayı güncelle' }));
    expect(await screen.findByText('Klauvie artık plan limitlerini okuyor.')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Terminal için kur…' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Terminalden kaldır…' })).toBeEnabled();
  });

  it('adds and removes the limits plugin only after the user confirmed what it does', async () => {
    const user = userEvent.setup();
    const approved = (limitsPlugin: TrustCandidateView['limitsPlugin']) =>
      trust({
        records: [record()],
        candidates: [
          candidate({
            status: 'connected',
            trusted: true,
            statusLine: 'notInstalled',
            limitsPlugin,
          }),
        ],
        claudeLimits: 'unavailable',
      });
    const plugin = { ...PLAN, added: [], updated: [], keepsBackup: false };
    const { baseElement } = renderScreen(approved('notInstalled'));
    invoke.mockResolvedValueOnce({ ...plugin, kind: 'installLimitsPlugin' });
    await user.click(await screen.findByRole('button', { name: 'Limitleri aç…' }));
    const dialog = await screen.findByRole('alertdialog', {
      name: 'Claude kullanım limitlerini aç',
    });
    expect(invoke).toHaveBeenLastCalledWith('plan_provider_setup', {
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
      kind: 'installLimitsPlugin',
    });
    expect(dialog).toHaveTextContent('Claude’a istek ya da mesaj göndermez');
    expect(dialog).toHaveTextContent('kimlik bilgilerini okumaz');
    expect(dialog).toHaveTextContent('deneysel');
    expect(dialog).not.toHaveTextContent('yedeği');
    await expectNoAxeViolations(baseElement as HTMLElement);

    invoke.mockResolvedValueOnce(approved('installed'));
    await user.click(within(dialog).getByRole('button', { name: 'Eklentiyi ekle' }));
    expect(await screen.findByText(/Eklenti eklendi/)).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Limitleri aç…' })).toBeNull();

    invoke.mockResolvedValueOnce({ ...plugin, kind: 'removeLimitsPlugin' });
    await user.click(screen.getByRole('button', { name: 'Limitleri kapat…' }));
    invoke.mockResolvedValueOnce(approved('notInstalled'));
    await user.click(await screen.findByRole('button', { name: 'Eklentiyi kaldır' }));
    expect(await screen.findByRole('button', { name: 'Limitleri aç…' })).toBeEnabled();
  });

  it('offers removal but no installation without a valid approval', async () => {
    const first = renderScreen(
      trust({
        candidates: [candidate({ statusLine: 'notInstalled', limitsPlugin: 'notInstalled' })],
      }),
    );
    await screen.findByText('Onay bekliyor');
    expect(screen.queryByRole('region', { name: /limitleri/i })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Terminal için kur…', hidden: true })).toBeNull();
    first.unmount();
    renderScreen(
      trust({ candidates: [candidate({ statusLine: 'outdated', limitsPlugin: 'installed' })] }),
    );
    expect(await screen.findByRole('button', { name: 'Terminalden kaldır…' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Limitleri kapat…' })).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Terminal için onar…' })).toBeNull();
  });

  it('explains a refused repair and asks again with a new plan', async () => {
    const user = userEvent.setup();
    renderScreen(
      trust({
        candidates: [
          candidate({
            provider: 'codex',
            status: 'notInstalled',
            liveVerified: false,
            health: 'disconnected',
          }),
        ],
      }),
    );
    invoke.mockResolvedValueOnce({
      ...PLAN,
      provider: 'codex',
      keepsBackup: false,
      providerReviewRequired: true,
    });
    await user.click(await screen.findByRole('button', { name: 'Hook’u ekle…' }));
    const dialog = await screen.findByRole('alertdialog');
    expect(dialog).toHaveTextContent('Dosya henüz yok, oluşturulacak.');
    expect(dialog).toHaveTextContent('O onayı Codex’te sen verirsin.');
    invoke.mockRejectedValueOnce({ kind: 'setup', reason: 'changed' });
    await user.click(within(dialog).getByRole('button', { name: 'Dosyayı güncelle' }));
    expect(await screen.findByText(/üzerine yazılmadı/)).toBeVisible();
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(screen.getByRole('button', { name: 'Hook’u ekle…' })).toBeEnabled();
  });

  it('never reads stored trust with a failing check as connected', async () => {
    renderScreen(
      trust({
        records: [record({ status: 'problem' })],
        candidates: [
          candidate({
            status: 'problem',
            liveVerified: false,
            health: 'disconnected',
            trusted: true,
          }),
        ],
      }),
    );
    expect(await screen.findByText('Bağlantı sorunu')).toBeVisible();
    expect(screen.queryByText('Bağlı')).toBeNull();
    expect(screen.getByText('Klauvie hook’u yok.')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Yeniden kontrol et' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Bağlantıyı kaldır…' })).toBeVisible();
  });

  it('shows a connected approval that no real event verified yet, without offering more', async () => {
    renderScreen(
      trust({
        records: [record()],
        candidates: [
          candidate({
            status: 'connected',
            liveVerified: false,
            health: 'configured',
            receiverAuthenticated: true,
            trusted: true,
          }),
        ],
      }),
    );
    expect(await screen.findByText('Bağlı')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'İzinleri değiştir…' })).toBeNull();
    expect(screen.getByText('Panel olayı')).toBeInTheDocument();
  });

  it('names a hook without activity and a folder that could not be read', async () => {
    renderScreen(
      trust({
        candidates: [
          candidate({ status: 'waitingForActivity', liveVerified: false, health: 'configured' }),
        ],
        unreadable: ['codex'],
      }),
    );
    expect(await screen.findByText('İlk etkinlik bekleniyor')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Bağlan…' })).toBeNull();
    expect(screen.getByText('Durum belirlenemedi')).toBeVisible();
    expect(screen.getByText(/Codex yapılandırma klasörü okunamadı/)).toBeVisible();
    expect(screen.queryByText('Kurulmadı')).toBeNull();
  });

  it('shows a re-approval need for an invalid approval, never connected', async () => {
    renderScreen(
      trust({
        records: [record({ validity: 'needsReapproval', status: 'approvalNeeded' })],
        candidates: [candidate({ trusted: true })],
      }),
    );
    expect(await screen.findByText('Onay bekliyor')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Yeniden onayla…' })).toBeVisible();
    expect(screen.queryByText('Bağlı')).toBeNull();
  });

  const SUBAGENTS_OPEN = [
    ...candidate().capabilities,
    { capability: 'subagents', vsCodePanel: true, cli: false },
  ] as const;
  const connectedWithNewEvent = (overrides: Partial<TrustCandidateView> = {}) =>
    trust({
      records: [
        record({
          selected: ['stop', 'claudeWrite', 'claudePermissionRequest', 'claudeAskUserQuestion'],
          active: ['stop', 'claudeWrite', 'claudePermissionRequest', 'claudeAskUserQuestion'],
        }),
      ],
      candidates: [
        candidate({
          status: 'connected',
          trusted: true,
          capabilities: [...SUBAGENTS_OPEN],
          ...overrides,
        }),
      ],
    });

  it('lets a connected approval add an event and never preselects the new one', async () => {
    const user = userEvent.setup();
    const { baseElement } = renderScreen(connectedWithNewEvent());
    expect(await screen.findByText('Bağlı')).toBeVisible();
    expect(
      screen.getByText('İzlemediğin olaylar: Alt ajanların başlaması ve bitmesi.'),
    ).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'İzinleri değiştir…' }));

    const form = screen.getByRole('form', { name: 'Bağlantıyı onayla' });
    expect(within(form).getByRole('radio', { name: 'VS Code paneli' })).toBeChecked();
    const added = within(form).getByRole('checkbox', {
      name: 'Alt ajanların başlaması ve bitmesi',
    });
    expect(added).not.toBeChecked();
    for (const box of within(form).getAllByRole('checkbox'))
      if (box !== added) expect(box).toBeChecked();
    await expectNoAxeViolations(baseElement as HTMLElement);

    // Another surface is a new declaration: nothing carries over to it.
    await user.click(within(form).getByRole('radio', { name: 'CLI' }));
    expect(within(form).queryAllByRole('checkbox')).toHaveLength(0);
    await user.click(within(form).getByRole('radio', { name: 'VS Code paneli' }));

    await user.click(
      within(form).getByRole('checkbox', { name: 'Alt ajanların başlaması ve bitmesi' }),
    );
    invoke.mockResolvedValueOnce(connectedWithNewEvent());
    await user.click(within(form).getByRole('button', { name: 'Onayı güncelle' }));
    expect(invoke).toHaveBeenLastCalledWith('approve_panel_trust', {
      approval: {
        provider: 'claude',
        configurationId: 'cfg-user',
        surface: 'vsCodePanel',
        capabilities: [
          'stop',
          'claudeWrite',
          'claudePermissionRequest',
          'claudeAskUserQuestion',
          'subagents',
        ],
      },
    });
  });

  it('lets the user take a permission back without removing the connection', async () => {
    const user = userEvent.setup();
    renderScreen(connectedWithNewEvent({ capabilities: [...candidate().capabilities] }));
    expect(await screen.findByText('Bağlı')).toBeVisible();
    expect(screen.queryByText(/İzlemediğin olaylar/)).toBeNull();
    const allowed = screen.getByRole('region', { name: 'İzin verilen olaylar' });
    expect(within(allowed).getAllByRole('listitem')).toHaveLength(4);

    await user.click(within(allowed).getByRole('button', { name: 'İzinleri değiştir…' }));
    await user.click(screen.getByRole('checkbox', { name: 'Sorular' }));
    const fewer = ['stop', 'claudeWrite', 'claudePermissionRequest'] as const;
    invoke.mockResolvedValueOnce(
      trust({
        records: [record({ selected: [...fewer], active: [...fewer] })],
        candidates: [candidate({ status: 'connected', trusted: true })],
      }),
    );
    await user.click(screen.getByRole('button', { name: 'Onayı güncelle' }));
    expect(invoke).toHaveBeenLastCalledWith('approve_panel_trust', {
      approval: {
        provider: 'claude',
        configurationId: 'cfg-user',
        surface: 'vsCodePanel',
        capabilities: [...fewer],
      },
    });
    expect(await screen.findByText('İzlemediğin olaylar: Sorular.')).toBeVisible();
    expect(within(allowed).getAllByRole('listitem')).toHaveLength(3);
  });

  it('asks for a verified check before permissions can change', async () => {
    renderScreen(
      connectedWithNewEvent({
        liveVerified: false,
        health: 'configured',
        receiverAuthenticated: true,
      }),
    );
    expect(
      await screen.findByText(/İzlemediğin olaylar: Alt ajanların başlaması ve bitmesi/),
    ).toBeVisible();
    expect(
      screen.getByText(
        'İzinleri değiştirmek için önce panelde bir sohbet yanıtını bitirsin, sonra yeniden kontrol et.',
      ),
    ).toBeVisible();
    expect(screen.queryByRole('button', { name: 'İzinleri değiştir…' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Yeniden kontrol et' })).toBeEnabled();
  });

  it('shows the silent startup check as checking', async () => {
    invoke.mockResolvedValue(
      trust({
        records: [record()],
        candidates: [
          candidate({ status: 'checking', liveVerified: false, health: 'checking', trusted: true }),
        ],
      }),
    );
    render(
      <ToastProvider>
        <Screen />
      </ToastProvider>,
    );
    expect(await screen.findByText('Kontrol ediliyor', { selector: '.intg-pill' })).toBeVisible();
  });

  it('always shows one card per provider and keeps project configurations collapsed', async () => {
    renderScreen(
      trust({
        candidates: [
          candidate({
            configurationId: 'cfg-project',
            scope: 'project',
            directory: 'D:\\app\\.claude',
          }),
          candidate(),
        ],
      }),
    );
    const cards = await screen.findAllByRole('article');
    expect(cards.map((card) => within(card).getByRole('heading').textContent)).toEqual([
      'Claude Code',
      'Codex',
    ]);
    expect(
      within(cards[1]!).getByText('Bu bilgisayarda Codex yapılandırması bulunamadı.'),
    ).toBeVisible();
    const others = within(cards[0]!).getByText('Projeye özel yapılandırmalar').closest('details')!;
    expect(others).not.toHaveAttribute('open');
    for (const path of within(others).getAllByText('D:\\app\\.claude'))
      expect(path).not.toBeVisible();
  });

  it('says which parts of a provider are installed, and when that is not known', async () => {
    const first = renderScreen(trust());
    expect(await screen.findByText('Program ve VS Code eklentisi kurulu')).toBeVisible();
    expect(screen.getByText('Bu bilgisayarda bulunamadı')).toBeVisible();
    first.unmount();
    environment = {
      ...ENVIRONMENT,
      claudeCode: 'undetermined',
      codex: 'undetermined',
      codexExtension: 'notFound',
    };
    renderScreen(trust());
    expect(await screen.findByText('VS Code eklentisi kurulu')).toBeVisible();
    expect(screen.getByText('Kurulu olup olmadığı anlaşılamadı')).toBeVisible();
  });

  it('shows how Klauvie Bridge stands and adds it only after its dialog', async () => {
    const user = userEvent.setup();
    const { baseElement } = renderScreen(trust());
    const bridge = await screen.findByRole('region', { name: 'Klauvie Bridge' });
    expect(
      await within(bridge).findByText(/VS Code penceresi Klauvie ile konuşuyor/),
    ).toBeVisible();
    expect(within(bridge).queryByRole('button', { name: 'VS Code’a ekle…' })).toBeNull();

    environment = {
      ...ENVIRONMENT,
      bridge: 'missing',
      bridgeTargets: [{ editor: 'stable', state: 'missing' }],
    };
    await user.click(within(bridge).getByRole('button', { name: 'Yeniden bak' }));
    await user.click(await within(bridge).findByRole('button', { name: 'VS Code’a ekle…' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Klauvie Bridge’i VS Code’a ekle' });
    await expectNoAxeViolations(baseElement as HTMLElement);
    expect(invoke, 'nothing is installed before the dialog is confirmed').toHaveBeenCalledTimes(1);
    environment = ENVIRONMENT;
    bridgeConnected = false;
    invoke.mockResolvedValueOnce(undefined);
    await user.click(within(dialog).getByRole('button', { name: 'Eklentiyi ekle' }));
    expect(invoke).toHaveBeenLastCalledWith('install_bridge', { editors: ['stable'] });
    expect(await within(bridge).findByText(/VS Code’u açtığında bağlanır/)).toBeVisible();
  });

  it('goes back into the first setup and names a failure', async () => {
    const user = userEvent.setup();
    renderScreen(trust({ records: [record()] }));
    const button = await screen.findByRole('button', { name: 'Kurulumu yeniden başlat' });
    expect(screen.getByText(/hook ayarların, oturum geçmişin ve tercihlerin/)).toBeVisible();
    restartSetup.mockRejectedValueOnce({ kind: 'storage' });
    await user.click(button);
    await waitFor(() => expect(button).toBeEnabled());
    await user.click(button);
    expect(restartSetup).toHaveBeenCalledTimes(2);
    expect(invoke, 'no approval, hook or setting changes').toHaveBeenCalledTimes(1);
  });

  it('offers a retry when nothing could be read', async () => {
    invoke.mockRejectedValueOnce({ kind: 'storage' });
    render(
      <ToastProvider>
        <Screen />
      </ToastProvider>,
    );
    expect(await screen.findByText('Entegrasyonlar okunamadı.')).toBeVisible();
    invoke.mockResolvedValueOnce(trust());
    await userEvent.click(screen.getByRole('button', { name: 'Yeniden dene' }));
    expect(await screen.findByRole('heading', { name: 'Claude Code' })).toBeVisible();
  });
});

describe('useTrust', () => {
  it('polls while a check runs and stops when it settles', async () => {
    invoke
      .mockResolvedValueOnce(trust({ candidates: [candidate({ health: 'checking' })] }))
      .mockResolvedValueOnce(trust());
    const { result } = renderHook(() => useTrust());
    await waitFor(() => expect(result.current.trust?.candidates[0]?.health).toBe('verified'), {
      timeout: 2000,
    });
    const calls = invoke.mock.calls.length;
    await new Promise((done) => setTimeout(done, 700));
    expect(invoke.mock.calls.length).toBe(calls);
  });
});

describe('Codex two-step approval note', () => {
  const codex = (overrides: Partial<TrustCandidateView>) =>
    candidate({
      provider: 'codex',
      capabilities: [{ capability: 'stop', vsCodePanel: true, cli: false }],
      ...overrides,
    });

  it('names Codex hook trust and Klauvie approval as separate steps', async () => {
    renderScreen(
      trust({
        candidates: [
          codex({ status: 'waitingForActivity', liveVerified: false, health: 'configured' }),
        ],
      }),
    );
    expect(await screen.findByText(/Codex iki ayrı onay ister/)).toBeInTheDocument();
    expect(screen.getByText(/Klauvie Codex güvenini vermez ve değiştirmez/)).toBeInTheDocument();
  });

  it('explains that a reaching hook without Klauvie approval only observes', async () => {
    renderScreen(trust({ candidates: [codex({ health: 'verified', trusted: false })] }));
    expect(
      await screen.findByText(/yalnız gözlemlenir, durum ve bildirim üretilmez/),
    ).toBeInTheDocument();
  });

  it('shows no Codex note for Claude', async () => {
    renderScreen(trust());
    await screen.findByRole('heading', { name: /Claude/ });
    expect(screen.queryByText(/Codex iki ayrı onay/)).not.toBeInTheDocument();
  });
});
