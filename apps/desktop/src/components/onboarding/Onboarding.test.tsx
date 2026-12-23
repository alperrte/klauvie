import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { OnboardingStep } from '../../api/types';
import { setLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
import { DEFAULT_VIE_SETTINGS, getVieSettings, setVieSettings } from '../../vie/settings';
import type { VieStageHandle, VieStagePhase } from '../../vie/useVieStage';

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

const view = (step: OnboardingStep) => ({
  status: 'inProgress',
  step,
  skipped: [],
  newerAvailable: false,
});

async function open(step: OnboardingStep, after?: OnboardingStep) {
  invoke.mockImplementation((command: string) => {
    if (command === 'onboarding') return Promise.resolve(view(step));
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

beforeEach(() => {
  invoke.mockReset();
  director.react.mockReset();
  director.demo.mockReset();
  stage.phase = 'ready';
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
    const { onClose } = await open('preferences', 'providers');
    await press('Şimdilik geç');
    expect(invoke).toHaveBeenCalledWith('change_onboarding', {
      change: { kind: 'skipStep', from: 'preferences' },
    });
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });
});

describe('accessibility', () => {
  it.each([
    ['welcome', 'tr'],
    ['welcome', 'en'],
    ['preferences', 'tr'],
    ['preferences', 'en'],
  ] as const)('%s has no axe violations in %s', async (step, language) => {
    setLanguagePreference(language);
    const { container } = await open(step);
    await expectNoAxeViolations(container);
  });
});
