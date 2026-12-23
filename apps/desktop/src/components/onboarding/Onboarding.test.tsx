import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { AppError, ConnectionStatus, EnvironmentView, OnboardingStep } from '../../api/types';
import { setLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
import { DEFAULT_VIE_SETTINGS, getVieSettings, setVieSettings } from '../../vie/settings';
import type { VieStageHandle, VieStagePhase } from '../../vie/useVieStage';
import { PROVIDER_CHOICE_KEY } from './providerChoice';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

// jsdom has no WebGL: the stage is replaced, and the tests read what the steps ask Vie to do.
const director = { react: vi.fn(), demo: vi.fn(), layout: vi.fn() };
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

const { Onboarding } = await import('./Onboarding');

const BOTH: EnvironmentView = {
  claudeCode: 'found',
  claudeCodeExtension: 'notFound',
  codex: 'found',
  codexExtension: 'notFound',
  vsCode: 'found',
  bridge: 'missing',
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
const trustView = (states: ConnectionStatus[]) => ({
  records: [],
  candidates: states.map((status, index) => ({
    provider: index === 0 ? 'claude' : 'codex',
    configurationId: 'c',
    scope: 'user',
    status,
  })),
  unreadable: [],
  loadFailed: false,
});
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
    if (command === 'panel_trust') {
      return 'kind' in trust ? Promise.reject(trust) : Promise.resolve(trustView(trust));
    }
    return after ? Promise.resolve(view(after)) : Promise.reject({ kind: 'storage' });
  });
  const onClose = vi.fn();
  // Also runs the effects: without them a click right after the first render is seen late.
  const result = await act(async () => render(<Onboarding onClose={onClose} />));
  return { ...result, onClose };
}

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
  stage.phase = 'ready';
  environment = {};
  trust = ['notInstalled', 'notInstalled'];
  window.localStorage.removeItem(PROVIDER_CHOICE_KEY);
  setVieSettings(DEFAULT_VIE_SETTINGS);
});

afterEach(() => vi.useRealTimers());

describe('Welcome', () => {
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
    expect(director.react.mock.calls).toEqual([[['E09_ClickWave']]]);
  });

  it('skips only this step, and closes when the next one has no screen yet', async () => {
    const { onClose } = await open('providerApproval', 'verification');
    await press('Şimdilik geç');
    expectSent('skipStep', 'providerApproval');
    await waitFor(() => expect(onClose).toHaveBeenCalled());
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
    expect(log.mock.calls).toEqual([['Klauvie could not read the approvals: timeout']]);
    log.mockRestore();
    trust = ['notInstalled', 'waitingForActivity'];
    await press('Yeniden dene');
    expect(states()).toEqual(['İlk etkinlik bekleniyor']);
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
