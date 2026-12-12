import { render, renderHook, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { TrustCandidateView, TrustRecordView, TrustView } from '../../api/types';
import { expectNoAxeViolations } from '../../test/axe';
import { NOW, session } from '../../test/factories';
import { ToastProvider } from '../ui';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

const { Integrations } = await import('./Integrations');
const { declaredSurface, useTrust } = await import('./useTrust');

const DIRECTORY = 'C:\\Users\\dev\\.claude';

function candidate(overrides: Partial<TrustCandidateView> = {}): TrustCandidateView {
  return {
    provider: 'claude',
    configurationId: 'cfg-user',
    scope: 'user',
    directory: DIRECTORY,
    health: 'verified',
    providerReviewMayBeRequired: false,
    capabilities: [
      { capability: 'stop', vsCodePanel: true, cli: false },
      { capability: 'claudeWrite', vsCodePanel: true, cli: false },
      { capability: 'claudePermissionRequest', vsCodePanel: true, cli: false },
      { capability: 'claudeAskUserQuestion', vsCodePanel: true, cli: false },
    ],
    trusted: false,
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
    loadFailed: false,
    ...overrides,
  };
}

function Screen() {
  return <Integrations state={useTrust()} />;
}

function renderScreen(initial: TrustView) {
  invoke.mockResolvedValueOnce(initial);
  return render(
    <ToastProvider>
      <Screen />
    </ToastProvider>,
  );
}

beforeEach(() => {
  invoke.mockReset();
});

describe('Integrations', () => {
  it('offers approval only after a verified check, with nothing preselected', async () => {
    const user = userEvent.setup();
    const { container } = renderScreen(trust());
    const form = await screen.findByRole('form', { name: 'Bağlantıyı onayla' });
    const approve = within(form).getByRole('button', { name: 'Onayla' });
    expect(approve).toHaveAttribute('aria-disabled', 'true');
    expect(within(form).queryAllByRole('checkbox')).toHaveLength(0);

    await user.click(within(form).getByRole('radio', { name: 'VS Code paneli' }));
    const boxes = within(form).getAllByRole('checkbox');
    expect(boxes).toHaveLength(4);
    for (const box of boxes) expect(box).not.toBeChecked();
    expect(approve).toHaveAttribute('aria-disabled', 'true');
    await expectNoAxeViolations(container);
  });

  it('lists capabilities the surface does not allow as not yet verified', async () => {
    const user = userEvent.setup();
    renderScreen(trust());
    await user.click(await screen.findByRole('radio', { name: 'CLI' }));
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
    await user.click(await screen.findByRole('radio', { name: 'VS Code paneli' }));
    await user.click(screen.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }));
    await user.click(screen.getByRole('radio', { name: 'CLI' }));
    expect(screen.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' })).not.toBeChecked();
  });

  it('approves with ids, the declared surface and the chosen events only', async () => {
    const user = userEvent.setup();
    renderScreen(trust());
    await user.click(await screen.findByRole('radio', { name: 'VS Code paneli' }));
    await user.click(screen.getByRole('checkbox', { name: 'İncelemeye hazır (Stop)' }));
    await user.click(screen.getByRole('checkbox', { name: 'İzin istekleri' }));
    invoke.mockResolvedValueOnce(
      trust({
        records: [record({ selected: ['stop', 'claudePermissionRequest'] })],
        candidates: [candidate({ trusted: true })],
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
    expect(screen.getByText('VS Code paneli (beyan)')).toBeVisible();
  });

  it('does not offer approval before the check is verified', async () => {
    const user = userEvent.setup();
    renderScreen(trust({ candidates: [candidate({ health: 'notChecked' })] }));
    expect(await screen.findByText('Kontrol edilmedi.')).toBeVisible();
    expect(screen.queryByRole('form')).toBeNull();
    invoke.mockResolvedValueOnce(trust({ candidates: [candidate({ health: 'disconnected' })] }));
    await user.click(screen.getByRole('button', { name: 'Bağlantıyı kontrol et' }));
    expect(invoke).toHaveBeenLastCalledWith('check_panel_trust', {
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
    });
    expect(await screen.findByText('Klauvie hook’u yok.')).toBeVisible();
    expect(screen.queryByRole('form')).toBeNull();
  });

  it('asks before revoking and explains what changes', async () => {
    const user = userEvent.setup();
    renderScreen(trust({ records: [record()], candidates: [] }));
    await user.click(await screen.findByRole('button', { name: 'Güveni geri al…' }));
    const confirm = screen.getByRole('group', { name: 'Güveni geri al' });
    expect(confirm).toHaveTextContent('Hook dosyalarına dokunulmaz.');
    expect(invoke).toHaveBeenCalledTimes(1);

    invoke.mockResolvedValueOnce(trust({ candidates: [] }));
    await user.click(within(confirm).getByRole('button', { name: 'Güveni geri al' }));
    expect(invoke).toHaveBeenLastCalledWith('revoke_panel_trust', {
      configuration: { provider: 'claude', configurationId: 'cfg-user' },
    });
    expect(await screen.findByText('Henüz onaylı bağlantı yok.')).toBeVisible();
  });

  it('shows a typed trust error and keeps the screen', async () => {
    const user = userEvent.setup();
    renderScreen(trust());
    await user.click(await screen.findByRole('radio', { name: 'VS Code paneli' }));
    await user.click(screen.getByRole('checkbox', { name: 'Sorular' }));
    invoke.mockRejectedValueOnce({ kind: 'trust', reason: 'healthNotVerified' });
    await user.click(screen.getByRole('button', { name: 'Onayla' }));
    expect(
      await screen.findByText(
        'Önce bağlantıyı kontrol et. Onay için doğrulanmış bir kontrol gerekiyor.',
      ),
    ).toBeVisible();
    expect(screen.getByRole('form', { name: 'Bağlantıyı onayla' })).toBeVisible();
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
    expect(await screen.findByRole('heading', { name: /Bulunan yapılandırmalar/ })).toBeVisible();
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

describe('declaredSurface', () => {
  it('maps a session to its approved configuration only', () => {
    const surfaceOf = declaredSurface(trust({ records: [record()] }));
    expect(surfaceOf(session({ configurationId: 'cfg-user' }))).toBe('vsCodePanel');
    expect(surfaceOf(session({ configurationId: 'other' }))).toBeUndefined();
    expect(surfaceOf(session({ configurationId: null }))).toBeUndefined();
    expect(surfaceOf(session({ provider: 'codex', configurationId: 'cfg-user' }))).toBeUndefined();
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
    renderScreen(trust({ candidates: [codex({ health: 'configured' })] }));
    expect(await screen.findByText(/Codex iki ayr� onay ister/)).toBeInTheDocument();
    expect(screen.getByText(/Klauvie Codex g�venini vermez ve de�i�tirmez/)).toBeInTheDocument();
  });

  it('explains that a reaching hook without Klauvie approval only observes', async () => {
    renderScreen(trust({ candidates: [codex({ health: 'verified', trusted: false })] }));
    expect(
      await screen.findByText(/yaln�z g�zlemlenir, durum ve bildirim �retilmez/),
    ).toBeInTheDocument();
  });

  it('shows no Codex note for Claude', async () => {
    renderScreen(trust());
    await screen.findByRole('heading', { name: /Claude/ });
    expect(screen.queryByText(/Codex iki ayr� onay/)).not.toBeInTheDocument();
  });
});
