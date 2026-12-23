import { act, fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { OnboardingStep } from '../../api/types';
import { setLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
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

async function open(step: OnboardingStep) {
  invoke.mockImplementation((command: string) => {
    if (command === 'onboarding') return Promise.resolve(view(step));
    return Promise.reject({ kind: 'storage' });
  });
  // Also runs the effects: without them a click right after the first render is seen late.
  const result = await act(async () => render(<Onboarding onClose={vi.fn()} />));
  return result;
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
});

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

  it('stays on the step and says so when the change cannot be saved', async () => {
    await open('welcome');
    await press('Başlayalım');
    expect(screen.getByRole('status')).toHaveTextContent('Bu adım kaydedilemedi. Yeniden dene.');
    expect(screen.getByRole('heading', { name: 'Merhaba, ben Vie.' })).toBeInTheDocument();
  });
});

describe('accessibility', () => {
  it.each([
    ['welcome', 'tr'],
    ['welcome', 'en'],
  ] as const)('%s has no axe violations in %s', async (step, language) => {
    setLanguagePreference(language);
    const { container } = await open(step);
    await expectNoAxeViolations(container);
  });
});
