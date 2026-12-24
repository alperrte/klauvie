import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type {
  AppError,
  Capability,
  ConnectionStatus,
  EnvironmentView,
  OnboardingStep,
  ProviderId,
  SetupPlanView,
} from '../../api/types';
import { CUE_WAIT_MS } from '../../vie/announcer';
import { CLIPS } from '../../vie/director';
import { setLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
import { DEFAULT_VIE_SETTINGS, getVieSettings, setVieSettings } from '../../vie/settings';
import type { VieStageHandle, VieStagePhase } from '../../vie/useVieStage';
import { PROVIDER_CHOICE_KEY } from './providerChoice';
import { FOLLOW_POLL_MS } from './useChosenConnections';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

// jsdom has no WebGL: the stage is replaced, and the tests read what the steps ask Vie to do.
const director = { react: vi.fn(), demo: vi.fn(), layout: vi.fn(), speak: vi.fn() };
const stage = { phase: 'ready' as VieStagePhase };
vi.mock('../../vie/useVieStage', async () => {
  const { useRef } = await import('react');
  return {
    useVieStage: () =>
      ({
        phase: stage.phase,
        use3d: stage.phase !== 'off',
        reduced: true,
        director: useRef(stage.phase === 'ready' ? director : null),
        stage: useRef(null),
        anchor: useRef(null),
        handlers: {},
      }) as unknown as VieStageHandle,
  };
});

// The recordings and the once-per-setup rule have their own tests.
const setupVoice = {
  saySetupLine: vi.fn(),
  translateSetupLine: vi.fn(),
  leaveSetup: vi.fn(),
};
vi.mock('../../vie/setupVoice', () => setupVoice);

const { Onboarding } = await import('./Onboarding');

const BOTH: EnvironmentView = {
  claudeCode: 'found',
  claudeCodeExtension: 'notFound',
  codex: 'found',
  codexExtension: 'notFound',
  vsCode: 'found',
  bridge: 'missing',
  bridgeTargets: [{ editor: 'stable', state: 'missing' }],
  configurations: [
    { provider: 'claude', configurationId: 'c', scope: 'user', hooks: 'installed' },
    { provider: 'codex', configurationId: 'x', scope: 'user', hooks: 'absent' },
  ],
  unreadable: [],
};
const NO_CLAUDE = { claudeCode: 'notFound', claudeCodeExtension: 'notFound' } as const;
const NO_CODEX = { codex: 'notFound', codexExtension: 'notFound' } as const;

/** What the next scans answer. */
let environment: Partial<EnvironmentView> | AppError;
/** What Rust says about Claude Code and Codex, or why it could not be read. */
let trust: [ConnectionStatus, ConnectionStatus] | AppError;
/** The providers whose connection a real event has verified in this run. */
let live: ProviderId[];
/** What the event contract knows per provider; Codex permission requests are closed. */
const EVENTS: Record<ProviderId, Capability[]> = {
  claude: ['stop', 'claudePermissionRequest', 'subagents'],
  codex: ['stop', 'codexRequestUserInput', 'claudeWrite'],
};
const trustView = (states: ConnectionStatus[]) => ({
  records: [],
  candidates: states.map((status, index) => {
    const provider: ProviderId = index === 0 ? 'claude' : 'codex';
    return {
      provider,
      configurationId: `${provider}-user`,
      scope: 'user',
      status,
      liveVerified: live.includes(provider),
      providerReviewMayBeRequired: provider === 'codex',
      capabilities: EVENTS[provider].map((capability) => ({
        capability,
        vsCodePanel: !(provider === 'codex' && capability === 'claudeWrite'),
        cli: false,
      })),
    };
  }),
  unreadable: [],
  loadFailed: false,
});
const PLAN: SetupPlanView = {
  planId: 7,
  kind: 'repairHooks',
  provider: 'codex',
  file: 'C:\\Users\\deniz\\.codex\\hooks.json',
  added: ['SessionStart', 'Stop'],
  updated: [],
  removed: [],
  keepsBackup: false,
  providerReviewRequired: true,
  keepsOwnStatusLine: false,
};
/** Why a change fails, by command. */
let refused: Partial<
  Record<
    'plan_provider_setup' | 'apply_provider_setup' | 'install_bridge' | 'approve_panel_trust',
    AppError
  >
>;
/** Whether an open VS Code window answers. */
let windowAnswers: boolean;
const scans = () => invoke.mock.calls.filter(([command]) => command === 'environment').length;
const choice = () => window.localStorage.getItem(PROVIDER_CHOICE_KEY);

const view = (step: OnboardingStep) => ({
  status: 'inProgress',
  step,
  skipped: [],
  newerAvailable: false,
});

async function open(step: OnboardingStep, after?: OnboardingStep) {
  invoke.mockImplementation((command: string) => {
    if (command === 'onboarding') return Promise.resolve(view(step));
    if (command === 'environment') {
      return 'kind' in environment
        ? Promise.reject(environment)
        : Promise.resolve({ ...BOTH, ...environment });
    }
    if (command === 'panel_trust' || command === 'check_panel_trust') {
      return 'kind' in trust ? Promise.reject(trust) : Promise.resolve(trustView(trust));
    }
    if (command === 'plan_provider_setup' || command === 'apply_provider_setup') {
      const error = refused[command];
      if (error) return Promise.reject(error);
      if (command === 'plan_provider_setup') return Promise.resolve(PLAN);
      environment = {
        configurations: BOTH.configurations.map((item) => ({ ...item, hooks: 'installed' })),
      };
      return Promise.resolve(trustView(['notInstalled', 'waitingForActivity']));
    }
    if (command === 'approve_panel_trust') {
      if (refused.approve_panel_trust) return Promise.reject(refused.approve_panel_trust);
      trust = ['connected', 'waitingForActivity'];
      return Promise.resolve(trustView(trust));
    }
    if (command === 'install_bridge') {
      if (refused.install_bridge) return Promise.reject(refused.install_bridge);
      environment = {
        bridge: 'current',
        bridgeTargets: [{ editor: 'stable', state: 'current' }],
      };
      return Promise.resolve(null);
    }
    if (command === 'bridge_connected') return Promise.resolve(windowAnswers);
    return after ? Promise.resolve(view(after)) : Promise.reject({ kind: 'storage' });
  });
  const onClose = vi.fn();
  // Also runs the effects: without them a click right after the first render is seen late.
  const result = await act(async () => render(<Onboarding onClose={onClose} />));
  return { ...result, onClose };
}

/** What each reaction played, without the line it may start. */
const reactions = () => director.react.mock.calls.map(([clips]) => clips as string[]);
/** The voice cue of the last reaction. */
const cue = () => act(() => director.react.mock.lastCall![1]());

const press = (name: string) =>
  act(async () => {
    fireEvent.click(screen.getByRole('button', { name }));
  });

const expectSent = (kind: 'advance' | 'skipStep', from: OnboardingStep) =>
  expect(invoke).toHaveBeenCalledWith('change_onboarding', { change: { kind, from } });

beforeEach(() => {
  invoke.mockReset();
  director.react.mockReset();
  director.demo.mockReset();
  director.speak.mockReset();
  for (const mock of Object.values(setupVoice)) mock.mockReset();
  stage.phase = 'ready';
  environment = {};
  trust = ['notInstalled', 'notInstalled'];
  live = [];
  refused = {};
  windowAnswers = false;
  window.localStorage.removeItem(PROVIDER_CHOICE_KEY);
  setVieSettings(DEFAULT_VIE_SETTINGS);
});

afterEach(() => vi.useRealTimers());

describe('Welcome', () => {
  it('greets on the wake-up, or on its own when the gesture is cut', async () => {
    vi.useFakeTimers();
    await open('welcome');
    expect(reactions()).toEqual([[CLIPS.wave]]);
    expect(setupVoice.saySetupLine).not.toHaveBeenCalled();
    const line = {};
    setupVoice.saySetupLine.mockReturnValue(line);
    await act(() => vi.advanceTimersByTimeAsync(CUE_WAIT_MS));
    expect(setupVoice.saySetupLine).toHaveBeenCalledExactlyOnceWith('setup_welcome', 'tr');
    expect(director.speak).toHaveBeenCalledExactlyOnceWith(line);
  });

  it('does not greet once the screen was left', async () => {
    vi.useFakeTimers();
    await open('welcome', 'preferences');
    const [, greet] = director.react.mock.lastCall!;
    await press('Başlayalım');
    act(() => greet());
    await act(() => vi.advanceTimersByTimeAsync(CUE_WAIT_MS));
    expect(setupVoice.saySetupLine).not.toHaveBeenCalled();
  });

  it('starts a running line over in a newly picked language', async () => {
    const line = {};
    setupVoice.translateSetupLine.mockImplementation((locale) => (locale === 'en' ? line : null));
    await open('welcome');
    expect(director.speak).not.toHaveBeenCalled();
    act(() => setLanguagePreference('en'));
    expect(director.speak).toHaveBeenCalledExactlyOnceWith(line);
    act(() => setLanguagePreference('tr'));
  });

  it('switches the whole screen to the picked language and keeps the English slogan', async () => {
    await open('welcome');
    expect(screen.getByRole('heading', { name: 'Merhaba, ben Vie.' })).toBeInTheDocument();
    expect(screen.getByText('Your little coding buddy.').closest('[lang]')).toHaveAttribute(
      'lang',
      'en',
    );
    fireEvent.click(screen.getByRole('radio', { name: 'English' }));
    expect(screen.getByRole('heading', { name: "Hi, I'm Vie." })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: 'English' })).toBeChecked();
    expect(screen.getByText('Your little coding buddy.')).toBeInTheDocument();
  });

  it.each(['loading', 'failed', 'off'] as const)('can be used while Vie is %s', async (phase) => {
    stage.phase = phase;
    await open('welcome', 'preferences');
    await press('Başlayalım');
    expect(screen.getByRole('heading', { name: 'Birbirimizi tanıyalım' })).toBeInTheDocument();
    expect(director.react).not.toHaveBeenCalled();
  });

  it('moves the focus to the next step’s heading', async () => {
    await open('welcome', 'preferences');
    await press('Başlayalım');
    expect(screen.getByRole('heading', { name: 'Birbirimizi tanıyalım' })).toHaveFocus();
  });

  it('stays on the step and says so when the change cannot be saved', async () => {
    await open('welcome');
    await press('Başlayalım');
    expect(screen.getByRole('status')).toHaveTextContent('Bu adım kaydedilemedi. Yeniden dene.');
    expect(screen.getByRole('heading', { name: 'Merhaba, ben Vie.' })).toBeInTheDocument();
  });
});

describe('Preferences', () => {
  it('greets with the nickname at once and waves once the typing stops', async () => {
    await open('preferences');
    vi.useFakeTimers();
    const field = screen.getByRole('textbox', { name: 'Vie sana nasıl hitap etsin?' });
    fireEvent.focus(field);
    fireEvent.change(field, { target: { value: 'Al' } });
    act(() => vi.advanceTimersByTime(500));
    fireEvent.change(field, { target: { value: 'Alp' } });
    expect(screen.getByText('Memnun oldum, Alp!')).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(500));
    expect(director.react).not.toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(5_000));
    expect(director.react.mock.calls).toEqual([[['E09_ClickWave']]]);
  });

  it('stores each personality and lets Vie show it', async () => {
    await open('preferences');
    fireEvent.click(screen.getByRole('radio', { name: /Sakin/ }));
    expect(getVieSettings().activity).toBe('quiet');
    expect(director.react).toHaveBeenLastCalledWith(['A07_Idle_Blink', 'A07_Idle_Tilt']);
    fireEvent.click(screen.getByRole('radio', { name: /Dengeli/ }));
    expect(getVieSettings().activity).toBe('balanced');
    expect(director.react).toHaveBeenLastCalledWith(['A07_Idle_Paw']);
    director.demo.mockReturnValue('noRoom');
    fireEvent.click(screen.getByRole('radio', { name: /Oyuncu/ }));
    expect(getVieSettings().activity).toBe('playful');
    expect(director.demo).toHaveBeenCalledWith('E08_StarPlay');
    expect(director.react).toHaveBeenLastCalledWith(['E10_Tickle']);
  });

  it('switches the voice lines off', async () => {
    await open('preferences');
    fireEvent.click(screen.getByRole('switch'));
    expect(getVieSettings().voice).toBe(false);
  });

  it('goes back to the welcome, where Vie only waves', async () => {
    await open('preferences');
    await press('Geri');
    expect(screen.getByRole('heading', { name: 'Merhaba, ben Vie.' })).toHaveFocus();
    expect(reactions()).toEqual([[CLIPS.wave]]);
  });

  it('skips only this step and shows the next one', async () => {
    const { onClose } = await open('providerApproval', 'verification');
    await press('Şimdilik geç');
    expectSent('skipStep', 'providerApproval');
    expect(screen.getByRole('heading', { level: 1, name: 'Bağlantılarına bakalım' })).toHaveFocus();
    expect(onClose).not.toHaveBeenCalled();
  });
});

describe('Providers', () => {
  const claude = () => screen.getByRole('checkbox', { name: 'Claude Code' });
  const codex = () => screen.getByRole('checkbox', { name: 'Codex' });

  it('shows what was found, never as connected, and picks what is there', async () => {
    environment = NO_CODEX;
    await open('providers', 'providers');
    expect(screen.getByText('Claude Code burada!')).toBeInTheDocument();
    expect(claude()).toBeChecked();
    expect(claude()).toHaveAccessibleDescription(
      'Program Bulundu VS Code eklentisi Bulunamadı Klauvie hook’u Eklenmiş',
    );
    expect(codex()).not.toBeChecked();
    expect(screen.queryByText('Bağlı')).not.toBeInTheDocument();
    await press('Devam et');
    expect(choice()).toBe('["claude"]');
    expectSent('advance', 'providers');
  });

  it('keeps a changed selection and brings it back', async () => {
    const { unmount } = await open('providers');
    expect(claude()).toBeChecked();
    expect(codex()).toBeChecked();
    fireEvent.click(claude());
    expect(choice()).toBe('["codex"]');
    unmount();
    await open('providers');
    expect(claude()).not.toBeChecked();
    expect(codex()).toBeChecked();
  });

  it('says when nothing was found, and can only be skipped until something is picked', async () => {
    environment = { ...NO_CLAUDE, ...NO_CODEX, vsCode: 'notFound', configurations: [] };
    await open('providers', 'providers');
    expect(screen.getByText(/Henüz ikisini de bulamadım/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Devam et' })).not.toBeInTheDocument();
    fireEvent.click(codex());
    expect(screen.getByRole('button', { name: 'Devam et' })).toBeInTheDocument();
    fireEvent.click(codex());
    await press('Şimdilik geç');
    expectSent('skipStep', 'providers');
  });

  it.each([
    ['what was found', {}, '["claude","codex"]', ['Claude Code hook’u', 'Codex hook’u']],
    ['the only tool found', NO_CODEX, '["claude"]', ['Claude Code hook’u']],
    ['nothing after an empty scan', { ...NO_CLAUDE, ...NO_CODEX }, null, []],
    ['nothing after a failed scan', { kind: 'timeout' } as AppError, null, []],
  ])('when skipped, both later steps go by the same choice: %s', async (_, scan, kept, hooks) => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    environment = scan;
    const skipped = await open('providers', 'connections');
    await press('Şimdilik geç');
    expectSent('skipStep', 'providers');
    expect(choice()).toBe(kept);
    // The next step finds both tools, so it would show them if it did not go by the choice.
    skipped.unmount();
    environment = {};
    const connections = await open('connections');
    const names = screen.queryAllByRole('heading', { level: 3, name: /hook’u$/ });
    expect(names.map((name) => name.textContent).sort()).toEqual(hooks);
    expect(screen.queryAllByText('Henüz bir araç seçmedin')).toHaveLength(hooks.length ? 0 : 1);
    connections.unmount();
    await open('providerApproval');
    expect(screen.queryAllByRole('definition')).toHaveLength(hooks.length);
    expect(screen.queryAllByText('Henüz bir araç seçmedin')).toHaveLength(hooks.length ? 0 : 1);
    log.mockRestore();
  });

  it('never calls something it could not look at "not found"', async () => {
    environment = {
      claudeCode: 'undetermined',
      claudeCodeExtension: 'undetermined',
      codex: 'undetermined',
      codexExtension: 'undetermined',
      vsCode: 'undetermined',
      bridge: 'undetermined',
      configurations: [],
      unreadable: ['claude', 'codex'],
    };
    await open('providers');
    expect(screen.getByText(/Her yere bakamadım/)).toBeInTheDocument();
    expect(screen.getAllByText('Belirlenemedi')).toHaveLength(6);
    expect(screen.getAllByText('Okunamadı')).toHaveLength(2);
    expect(screen.queryByText('Bulunamadı')).not.toBeInTheDocument();
  });

  it('says why a scan failed, logs only its kind and can look again', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    environment = { kind: 'timeout' };
    await open('providers');
    expect(screen.getByText('Yanıt zamanında gelmedi. Yeniden dene.')).toBeInTheDocument();
    expect(log.mock.calls).toEqual([['Klauvie could not look at the environment: timeout']]);
    log.mockRestore();
    environment = {};
    await press('Yeniden tara');
    expect(screen.getByText('İkisi de burada!')).toBeInTheDocument();
    await press('Yeniden tara');
    expect(screen.getByText('Yeniden baktım, değişen bir şey yok.')).toBeInTheDocument();
  });

  it('scans once per request, and Vie thinks only while it runs', async () => {
    await open('providers');
    expect(scans()).toBe(1);
    expect(director.react).toHaveBeenLastCalledWith(['A07_Idle_Look']);
    let answer: (view: EnvironmentView) => void = () => {};
    invoke.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await press('Yeniden tara');
    await press('Yeniden tara');
    expect(scans()).toBe(2);
    expect(screen.getByText('Bir bakayım…')).toBeInTheDocument();
    expect(director.react).toHaveBeenLastCalledWith([
      'A04_Thinking_In',
      'A04_Thinking_Hold',
      'A04_Thinking_Out',
    ]);
    await act(async () => answer({ ...BOTH, ...NO_CLAUDE }));
    expect(screen.getByText('Codex burada!')).toBeInTheDocument();
    expect(director.react).toHaveBeenLastCalledWith(['A07_Idle_Look']);
  });
});

describe('Connections', () => {
  const list = (name: string) => within(screen.getByRole('region', { name }));

  it('keeps what is missing apart from what is in place, and can only be skipped', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude","codex"]');
    await open('connections', 'connections');
    expect(list('Yerinde olanlar').getByRole('heading', { level: 3 })).toHaveTextContent(
      'Claude Code hook’u',
    );
    const missing = list('Eksik olanlar').getAllByRole('heading', { level: 3 });
    expect(missing.map((item) => item.textContent)).toEqual([
      'Codex hook’u',
      'Klauvie Bridgeİsteğe bağlı',
    ]);
    expect(screen.getByText('2 eksik var, acelesi yok.')).toBeInTheDocument();
    expect(screen.queryByText('Bağlı')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Devam et' })).not.toBeInTheDocument();
    expect(director.react).toHaveBeenLastCalledWith(['R01_ReadyToReview']);
    await press('Şimdilik geç');
    expectSent('skipStep', 'connections');
  });

  it('follows the choice and tells which file a hook would change', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["codex"]');
    environment = { vsCode: 'notFound' };
    await open('connections');
    expect(screen.queryByText(/Claude Code/)).not.toBeInTheDocument();
    expect(screen.queryByText('Klauvie Bridge')).not.toBeInTheDocument();
    const detail = screen.getByRole('button', { name: 'Teknik ayrıntı: Codex hook’u' });
    expect(detail).toHaveAttribute('aria-expanded', 'false');
    expect(screen.getByText(/hooks\.json/)).not.toBeVisible();
    await press('Teknik ayrıntı: Codex hook’u');
    expect(screen.getByText(/hooks\.json/)).toBeVisible();
  });

  it('adds a hook only after the dialog that explains it was confirmed', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude","codex"]');
    await open('connections');
    expect(screen.getByText(/Sen onaylamadan hiçbir dosya değişmez/)).toBeInTheDocument();
    await press('Hook’u ekle…: Codex hook’u');
    const dialog = screen.getByRole('alertdialog', { name: 'Hook ayarlarını güncelle' });
    expect(invoke).toHaveBeenLastCalledWith('plan_provider_setup', {
      configuration: { provider: 'codex', configurationId: 'x' },
      kind: 'repairHooks',
    });
    expect(dialog).toHaveTextContent('tek bir Codex ayar dosyasına küçük bir kayıt ekleyecek');
    expect(within(dialog).getByText(/hooks\.json/)).not.toBeVisible();
    await press('Vazgeç');
    expect(invoke).not.toHaveBeenCalledWith('apply_provider_setup', expect.anything());

    await press('Hook’u ekle…: Codex hook’u');
    await press('Dosyayı güncelle');
    expect(invoke).toHaveBeenCalledWith('apply_provider_setup', { planId: 7 });
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
    expect(list('Yerinde olanlar').getAllByRole('listitem')).toHaveLength(2);
    expect(screen.queryByText('Bağlı')).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole('button', { name: 'Yeniden tara' })).toHaveFocus());
  });

  it('says beside the hook why it was not added, and leaves the others alone', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude","codex"]');
    refused = { plan_provider_setup: { kind: 'setup', reason: 'conflict' } };
    await open('connections');
    await press('Hook’u ekle…: Codex hook’u');
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
    const row = list('Eksik olanlar').getAllByRole('listitem')[0]!;
    expect(within(row).getByRole('alert')).not.toBeEmptyDOMElement();

    refused = { apply_provider_setup: { kind: 'setup', reason: 'changed' } };
    const before = scans();
    await press('Hook’u ekle…: Codex hook’u');
    await press('Dosyayı güncelle');
    expect(scans()).toBe(before + 1);
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
    expect(screen.getAllByRole('alert')).toHaveLength(1);
    expect(list('Yerinde olanlar').getAllByRole('listitem')).toHaveLength(1);
  });

  it('adds the Bridge only after its dialog, and says connected only when a window answers', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude"]');
    await open('connections');
    expect(invoke).not.toHaveBeenCalledWith('bridge_connected');
    await press('VS Code’a ekle…: Klauvie Bridge');
    const dialog = screen.getByRole('alertdialog', { name: 'Klauvie Bridge’i VS Code’a ekle' });
    expect(dialog).toHaveTextContent('Ekleneceği yer: Visual Studio Code');
    expect(dialog).toHaveTextContent('internetten bir şey indirmez');
    await expectNoAxeViolations(dialog);
    await press('Vazgeç');
    expect(invoke).not.toHaveBeenCalledWith('install_bridge', expect.anything());

    await press('VS Code’a ekle…: Klauvie Bridge');
    await press('Eklentiyi ekle');
    expect(invoke).toHaveBeenCalledWith('install_bridge', { editors: ['stable'] });
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
    expect(list('Yerinde olanlar').getByText(/^Kurulu\. VS Code’u açtığında/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /VS Code’a ekle/ })).not.toBeInTheDocument();

    windowAnswers = true;
    await act(async () => void fireEvent.focus(window));
    expect(screen.getByText(/açık bir VS Code penceresi Klauvie ile/)).toBeInTheDocument();
  });

  it('names every VS Code an update goes to, and asks for a reload even with an answer', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude"]');
    environment = {
      bridge: 'outdated',
      bridgeTargets: [
        { editor: 'stable', state: 'outdated' },
        { editor: 'insiders', state: 'missing' },
      ],
    };
    windowAnswers = true;
    await open('connections');
    await press('Güncelle…: Klauvie Bridge');
    expect(screen.getByRole('alertdialog')).toHaveTextContent(
      'Visual Studio Code, Visual Studio Code Insiders',
    );
    await press('Eklentiyi güncelle');
    expect(invoke).toHaveBeenCalledWith('install_bridge', { editors: ['stable', 'insiders'] });
    expect(screen.getByText(/^Güncellendi\. Açık VS Code pencereleri/)).toBeInTheDocument();
  });

  it('says beside the Bridge why it was not added, and looks again', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude"]');
    refused = { install_bridge: { kind: 'bridge', reason: 'refused' } };
    await open('connections');
    const before = scans();
    await press('VS Code’a ekle…: Klauvie Bridge');
    await press('Eklentiyi ekle');
    expect(scans()).toBe(before + 1);
    const row = list('Eksik olanlar').getByRole('listitem');
    expect(within(row).getByRole('alert')).toHaveTextContent('VS Code eklentiyi ekleyemedi');
  });

  it('offers no Bridge where VS Code has no folder of its own', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude"]');
    environment = { bridgeTargets: [] };
    await open('connections');
    expect(screen.getByText(/kurulu olduğu klasör bulunamadı/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /VS Code’a ekle/ })).not.toBeInTheDocument();
  });

  it('asks to open a tool once that has no settings yet', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["codex"]');
    environment = { configurations: [] };
    await open('connections');
    expect(screen.getByText(/Codex ayarlarını henüz oluşturmamış/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Hook’u ekle/ })).not.toBeInTheDocument();
  });

  it('counts as done only when everything is in place', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude"]');
    environment = { bridge: 'current' };
    await open('connections', 'connections');
    expect(screen.getByText('Her şey yerli yerinde!')).toBeInTheDocument();
    await press('Devam et');
    expectSent('advance', 'connections');
  });

  it('says what could not be checked instead of calling it missing', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude"]');
    environment = { bridge: 'undetermined', configurations: [], unreadable: ['claude'] };
    await open('connections');
    expect(list('Kontrol edilemeyenler').getAllByRole('listitem')).toHaveLength(2);
    expect(screen.queryByRole('region', { name: 'Eksik olanlar' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Şimdilik geç' })).toBeInTheDocument();
  });

  it('says why the check failed and can try again', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude","codex"]');
    environment = { kind: 'timeout' };
    await open('connections');
    log.mockRestore();
    expect(screen.getByText('Yanıt zamanında gelmedi. Yeniden dene.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Şimdilik geç' })).toBeInTheDocument();
    environment = {};
    await press('Yeniden tara');
    expect(screen.getByRole('region', { name: 'Eksik olanlar' })).toBeInTheDocument();
  });

  it('leads back to the choice when no tool was picked, without losing its place', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '[]');
    await open('connections');
    expect(screen.getByText('Henüz bir araç seçmedin')).toBeInTheDocument();
    await press('Araç seç');
    expect(screen.getByRole('heading', { name: 'Çalışma ortamını keşfedelim' })).toHaveFocus();
    fireEvent.click(screen.getByRole('checkbox', { name: 'Codex' }));
    await press('Devam et');
    expect(screen.getByRole('heading', { name: 'Codex hook’u' })).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith('change_onboarding', expect.anything());
  });
});

describe('Provider approval', () => {
  const CHOOSE_CLAUDE = 'Claude Code için olayları seç…';
  const pick = (...providers: string[]) =>
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, JSON.stringify(providers));
  const states = () => screen.getAllByRole('definition').map((state) => state.textContent);

  it('orders the approvals around the first real activity, and gives none', async () => {
    pick('claude', 'codex');
    trust = ['approvalNeeded', 'waitingForActivity'];
    await open('providerApproval', 'providerApproval');
    const order = screen.getAllByRole('heading', { level: 2 }).map((item) => item.textContent);
    expect(order).toEqual(['1 Sağlayıcının onayı', 'İlk gerçek etkinlik', '2 Klauvie onayı']);
    expect(states()).toEqual(['Onay bekliyor', 'İlk etkinlik bekleniyor']);
    expect(director.react.mock.calls).toEqual([
      [['A04_Thinking_In', 'A04_Thinking_Hold', 'A04_Thinking_Out']],
    ]);
    expect(screen.queryByRole('button', { name: 'Devam et' })).not.toBeInTheDocument();
    await press('Şimdilik geç');
    expectSent('skipStep', 'providerApproval');
    const commands = new Set(invoke.mock.calls.map(([command]) => command));
    expect([...commands].sort()).toEqual(['change_onboarding', 'onboarding', 'panel_trust']);
  });

  it('keeps what Codex asks for apart from Claude Code', async () => {
    pick('claude');
    const { unmount } = await open('providerApproval');
    expect(screen.getByText('Klauvie hook’u için ayrı bir onay istemez.')).toBeInTheDocument();
    expect(screen.queryByText(/Codex|Bu onayı yalnız sen/)).not.toBeInTheDocument();
    unmount();
    pick('codex');
    await open('providerApproval');
    expect(screen.getByText(/klauvie-hook\.exe/)).toBeInTheDocument();
    expect(screen.getByText(/Bu onayı yalnız sen verirsin/)).toBeInTheDocument();
    expect(screen.queryByText(/Claude Code|ayrı bir onay istemez/)).not.toBeInTheDocument();
  });

  it.each([
    [
      'tr',
      /Klauvie klasöründeki klauvie-hook\.exe.*Görünen ad kanıt değildir; emin değilsen güvenme/,
    ],
    [
      'en',
      /klauvie-hook\.exe from Klauvie’s folder and nothing else.*name is no proof.*unsure, don’t/,
    ],
  ] as const)(
    'never lets the name of a Codex hook be enough to trust it (%s)',
    async (lang, rule) => {
      setLanguagePreference(lang);
      pick('codex');
      await open('providerApproval');
      expect(screen.getByText(/klauvie-hook\.exe/)).toHaveTextContent(rule);
    },
  );

  it('counts as done only when every chosen tool is connected', async () => {
    pick('claude');
    trust = ['connected', 'notInstalled'];
    await open('providerApproval', 'providerApproval');
    expect(states()).toEqual(['Bağlı']);
    await press('Devam et');
    expectSent('advance', 'providerApproval');
  });

  it('says why the approvals could not be read, logs only the kind and can retry', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    pick('codex');
    trust = { kind: 'timeout' };
    await open('providerApproval');
    expect(screen.getByText('Yanıt zamanında gelmedi. Yeniden dene.')).toBeInTheDocument();
    expect(log.mock.calls).toEqual([['Klauvie could not read the connections: timeout']]);
    log.mockRestore();
    trust = ['notInstalled', 'waitingForActivity'];
    await press('Yeniden dene');
    expect(states()).toEqual(['İlk etkinlik bekleniyor']);
  });

  it('opens Klauvie’s approval only for a tool that a real event has just verified', async () => {
    pick('claude', 'codex');
    trust = ['approvalNeeded', 'approvalNeeded'];
    live = ['codex'];
    await open('providerApproval');
    expect(screen.queryByRole('button', { name: CHOOSE_CLAUDE })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Codex için olayları seç…' })).toBeInTheDocument();
  });

  it('preselects nothing and sends exactly what was chosen', async () => {
    pick('claude');
    trust = ['approvalNeeded', 'notInstalled'];
    live = ['claude'];
    const { container } = await open('providerApproval');
    await press(CHOOSE_CLAUDE);
    const dialog = screen.getByRole('dialog', { name: 'Claude Code için Klauvie onayı' });
    const [panel] = within(dialog).getAllByRole('radio');
    expect(panel).toHaveFocus();
    for (const radio of within(dialog).getAllByRole('radio')) expect(radio).not.toBeChecked();
    fireEvent.click(panel!);
    const events = within(dialog).getAllByRole('checkbox');
    expect(events).toHaveLength(3);
    for (const event of events) expect(event).not.toBeChecked();
    expect(within(dialog).getByRole('button', { name: 'Onayla' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );
    await expectNoAxeViolations(container);
    fireEvent.click(events[1]!);
    await press('Onayla');
    const sent = invoke.mock.calls.filter(([command]) => command === 'approve_panel_trust');
    expect(sent.map(([, args]) => args)).toEqual([
      {
        approval: {
          provider: 'claude',
          configurationId: 'claude-user',
          surface: 'vsCodePanel',
          capabilities: ['claudePermissionRequest'],
        },
      },
    ]);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(states()).toEqual(['Bağlı']);
  });

  it('keeps the dialog open and says why an approval was refused', async () => {
    pick('claude');
    trust = ['approvalNeeded', 'notInstalled'];
    live = ['claude'];
    refused = { approve_panel_trust: { kind: 'trust', reason: 'healthNotVerified' } };
    await open('providerApproval');
    await press(CHOOSE_CLAUDE);
    const dialog = screen.getByRole('dialog');
    fireEvent.click(within(dialog).getAllByRole('radio')[0]!);
    fireEvent.click(within(dialog).getAllByRole('checkbox')[0]!);
    await press('Onayla');
    expect(within(dialog).getByRole('status')).not.toBeEmptyDOMElement();
    // The connections themselves could still be read.
    expect(states()).toEqual(['Onay bekliyor']);
    await press('Vazgeç');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('lists only what can be watched, and names what Codex cannot do yet', async () => {
    pick('claude', 'codex');
    const { container } = await open('providerApproval');
    const opener = screen.getByRole('button', { name: 'Neler izlenebilir?' });
    opener.focus();
    await press('Neler izlenebilir?');
    const dialog = screen.getByRole('dialog', { name: 'Klauvie neleri izleyebilir?' });
    const [claude, codex] = within(dialog).getAllByRole('list');
    expect(within(claude!).getAllByRole('listitem')).toHaveLength(3);
    expect(within(codex!).getAllByRole('listitem')).toHaveLength(2);
    expect(dialog).toHaveTextContent('İzin istekleri henüz izlenemiyor.');
    await expectNoAxeViolations(container);
    await press('Kapat');
    expect(opener).toHaveFocus();
  });

  it('leads back to the choice when no tool was picked', async () => {
    pick();
    await open('providerApproval');
    expect(screen.queryByText('Klauvie onayı')).not.toBeInTheDocument();
    await press('Araç seç');
    expect(screen.getByRole('heading', { name: 'Çalışma ortamını keşfedelim' })).toHaveFocus();
  });
});

describe('accessibility', () => {
  it.each([
    ['welcome', 'tr'],
    ['welcome', 'en'],
    ['preferences', 'tr'],
    ['preferences', 'en'],
    ['providers', 'tr'],
    ['providers', 'en'],
    ['connections', 'tr'],
    ['connections', 'en'],
    ['providerApproval', 'tr'],
    ['providerApproval', 'en'],
  ] as const)('%s has no axe violations in %s', async (step, language) => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude","codex"]');
    setLanguagePreference(language);
    const { container } = await open(step);
    await expectNoAxeViolations(container);
  });
});

describe('Verification', () => {
  const both = () => window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude","codex"]');
  const TEST_MESSAGE = 'Beklemeden denemek ister misin?';
  const rows = () => within(screen.getByRole('list')).getAllByRole('listitem');

  it('keeps "connected" apart from "verified live"', async () => {
    both();
    trust = ['connected', 'connected'];
    live = ['claude'];
    const { container } = await open('verification', 'celebration');
    const [claude, codex] = rows();
    expect(claude).toHaveTextContent('Bağlı Bu açılışta canlı doğrulandı');
    expect(codex).toHaveTextContent('Bağlı Bu açılışta henüz etkinlik gelmedi');
    expect(codex).not.toHaveTextContent('canlı doğrulandı');
    expect(screen.getByText('Bağlıyız. İlk etkinliği bekliyorum.')).toBeInTheDocument();
    expect(director.react).toHaveBeenLastCalledWith([CLIPS.wave]);
    await expectNoAxeViolations(container);
    await press('Devam et');
    expectSent('advance', 'verification');
  });

  it.each([
    [['connected', 'problem'], 'Bir yerde kopukluk var.'],
    [['undetermined', 'connected'], 'Emin olamadım. Bir daha bakalım mı?'],
    [['connected', 'waitingForActivity'], 'Az kaldı, acelesi yok.'],
    [['notInstalled', 'notInstalled'], 'Henüz duyamıyorum. Sonra da bağlanabiliriz.'],
  ] as const)('never sounds better than the worst connection: %j', async (states, note) => {
    both();
    trust = [...states];
    live = ['claude', 'codex'];
    await open('verification', 'celebration');
    expect(screen.getByText(note)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Devam et' })).not.toBeInTheDocument();
    await press('Şimdilik geç');
    expectSent('skipStep', 'verification');
  });

  it('says what comes next, and warns only for Codex about its own review', async () => {
    both();
    trust = ['waitingForActivity', 'waitingForActivity'];
    await open('verification');
    const [claude, codex] = rows();
    expect(claude).toHaveTextContent('Claude Code ile her zamanki gibi çalış');
    expect(claude).not.toHaveTextContent('güvenmeni');
    expect(codex).toHaveTextContent('Codex önce hook’a güvenmeni isteyebilir.');
  });

  it('offers the approval only once a real event has arrived in this run', async () => {
    both();
    trust = ['approvalNeeded', 'approvalNeeded'];
    live = ['claude'];
    await open('verification');
    const [claude, codex] = rows();
    expect(claude).toHaveTextContent('Sırada senin onayın var');
    expect(codex).toHaveTextContent('Önce Codex ile her zamanki gibi çalış');
    expect(within(codex!).queryByRole('button')).not.toBeInTheDocument();
    fireEvent.click(within(claude!).getByRole('button'));
    expect(screen.getByRole('dialog', { name: /Claude Code/ })).toBeInTheDocument();
  });

  it('looks for the first activity while it waits, and stops once it has arrived', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude"]');
    trust = ['waitingForActivity', 'notInstalled'];
    vi.useFakeTimers();
    await open('verification');
    const reads = () => invoke.mock.calls.filter(([command]) => command === 'panel_trust').length;
    const wait = () => act(() => vi.advanceTimersByTimeAsync(FOLLOW_POLL_MS));
    expect(reads()).toBe(1);
    await wait();
    expect(reads()).toBe(2);
    trust = ['approvalNeeded', 'notInstalled'];
    live = ['claude'];
    await wait();
    expect(rows()[0]).toHaveTextContent('Onay bekliyor');
    const arrived = reads();
    await wait();
    await wait();
    expect(reads()).toBe(arrived);
    await act(async () => void window.dispatchEvent(new Event('focus')));
    expect(reads()).toBe(arrived + 1);
  });

  it('never polls for a tool that needs the user first', async () => {
    both();
    trust = ['notInstalled', 'problem'];
    vi.useFakeTimers();
    await open('verification');
    await act(() => vi.advanceTimersByTimeAsync(FOLLOW_POLL_MS * 3));
    const reads = invoke.mock.calls.filter(([command]) => command === 'panel_trust');
    expect(reads).toHaveLength(1);
    expect(screen.queryByText(TEST_MESSAGE)).not.toBeInTheDocument();
  });

  it.each([
    [() => Promise.resolve(), 'Kopyalandı.'],
    [() => Promise.reject(new Error('denied')), 'Kopyalanamadı. Metni seçip kendin kopyala.'],
  ])('copies the optional test message, or says that it could not', async (write, said) => {
    const writeText = vi.fn(write);
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText } });
    both();
    trust = ['waitingForActivity', 'connected'];
    const { container } = await open('verification');
    await press(TEST_MESSAGE);
    await press('Mesajı kopyala');
    expect(writeText).toHaveBeenCalledExactlyOnceWith(expect.stringContaining('bağlantı denemesi'));
    expect(screen.getByText(said)).toBeVisible();
    await expectNoAxeViolations(container);
    Reflect.deleteProperty(navigator, 'clipboard');
  });

  it('checks each chosen connection again on request, and only then', async () => {
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, '["claude"]');
    trust = ['undetermined', 'undetermined'];
    await open('verification');
    const checks = () => invoke.mock.calls.filter(([command]) => command === 'check_panel_trust');
    expect(checks()).toEqual([]);
    trust = ['connected', 'undetermined'];
    live = ['claude'];
    await press('Yeniden kontrol et');
    expect(checks().map(([, args]) => args)).toEqual([
      { configuration: { provider: 'claude', configurationId: 'claude-user' } },
    ]);
    expect(rows()[0]).toHaveTextContent('Bu açılışta canlı doğrulandı');
    expect(screen.getByText('Seni net duyuyorum!')).toBeInTheDocument();
  });

  it('claims nothing when the connections cannot be read, and can try again', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    both();
    trust = { kind: 'storage' };
    await open('verification');
    expect(screen.getByText('Bu kez bakamadım. Yeniden deneyelim mi?')).toBeInTheDocument();
    expect(screen.queryByRole('list')).not.toBeInTheDocument();
    expect(log.mock.calls).toEqual([['Klauvie could not read the connections: storage']]);
    trust = ['connected', 'connected'];
    await press('Yeniden kontrol et');
    expect(rows()).toHaveLength(2);
    log.mockRestore();
  });
});

describe('Celebration', () => {
  const title = () => screen.getByRole('heading', { level: 1 });
  // The save error of the buttons is a second status.
  const lead = () => screen.getAllByRole('status')[0];
  const choose = (...providers: ProviderId[]) =>
    window.localStorage.setItem(PROVIDER_CHOICE_KEY, JSON.stringify(providers));

  it('celebrates a connection that a real event has verified', async () => {
    choose('claude');
    trust = ['connected', 'notInstalled'];
    live = ['claude'];
    const { container } = await open('celebration');
    expect(title()).toHaveTextContent('Birlikte çalışmaya hazırız, Boss!');
    expect(lead()).toHaveTextContent('Bağlantı canlı.');
    expect(reactions()).toEqual([[CLIPS.celebrate]]);
    cue();
    expect(setupVoice.saySetupLine.mock.calls).toEqual([['setup_verified', 'tr']]);
    const tools = screen.getByRole('list', { name: 'Araçların' });
    expect(within(tools).getAllByRole('listitem')).toHaveLength(1);
    expect(screen.queryByRole('button', { name: 'Kurulumu atla' })).not.toBeInTheDocument();
    await expectNoAxeViolations(container);
  });

  it.each([
    [['connected', 'connected'], [], 'hazırız, Boss!', 'İlk gerçek etkinlikte canlı olduğunu'],
    [['connected', 'problem'], [], 'hazırız, Boss!', 'Biri bağlandı, diğeri eksik.'],
    [['approvalNeeded', 'notInstalled'], ['claude'], 'Neredeyse', 'Henüz çalışan bir bağlantı yok'],
  ] as const)(
    'never celebrates without a live one: %j',
    async (states, verified, words, detail) => {
      choose('claude', 'codex');
      trust = [...states];
      live = [...verified];
      await open('celebration');
      expect(title()).toHaveTextContent(words);
      expect(lead()).toHaveTextContent(detail);
      expect(reactions()).toEqual([[CLIPS.wave]]);
      cue();
      // Connected without a real event yet: ready, never verified. Not connected: silence.
      expect(setupVoice.saySetupLine.mock.calls).toEqual(
        states.some((state) => state === 'connected') ? [['setup_ready', 'tr']] : [],
      );
    },
  );

  it('speaks without a 3D Vie too', async () => {
    vi.useFakeTimers();
    stage.phase = 'off';
    choose('claude');
    trust = ['connected', 'notInstalled'];
    live = ['claude'];
    await open('celebration');
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(setupVoice.saySetupLine).toHaveBeenCalledWith('setup_verified', 'tr');
  });

  it('says so when no tool was picked, or when the connections cannot be read', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    choose();
    const { unmount } = await open('celebration');
    expect(title()).toHaveTextContent('Neredeyse hazırız, Boss.');
    expect(lead()).toHaveTextContent('bir araç seçmedin');
    unmount();
    choose('claude');
    trust = { kind: 'storage' };
    await open('celebration');
    expect(title()).toHaveTextContent('Neredeyse hazırız, Boss.');
    expect(lead()).toHaveTextContent('durumunu okuyamadım');
    log.mockRestore();
  });

  it('ends the setup, and leaves it even when that cannot be saved', async () => {
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    const { onClose } = await open('celebration');
    await press('Klauvie’yi aç');
    expect(invoke).toHaveBeenCalledWith('change_onboarding', { change: { kind: 'complete' } });
    expect(onClose).toHaveBeenCalledExactlyOnceWith(true);
    log.mockRestore();
  });
});
