import { fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { setLanguagePreference, getLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
import type { Speech } from '../../vie/voice';
import { DEFAULT_NICKNAME, getVieSettings } from '../../vie/settings';
import { ToastProvider } from '../ui';

const invoke = vi.fn();
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));

// Whether the local (gitignored) recordings exist differs per machine: the test decides.
const voice = vi.hoisted(() => ({
  hasVoice: vi.fn(() => false),
  previewSpeech: vi.fn((): Speech | null => null),
}));
vi.mock('../../vie/voice', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../vie/voice')>()),
  hasVoice: voice.hasVoice,
  previewSpeech: voice.previewSpeech,
}));

const { Settings } = await import('./Settings');

/** The stored retention; `set_retention` changes it, `fail` makes reads reject. */
function backend(initial: 'seven' | 'thirty' = 'thirty', fail = false) {
  let stored = initial;
  invoke.mockImplementation((command: string, args?: { retention: 'seven' | 'thirty' }) => {
    if (command === 'retention') {
      return fail ? Promise.reject({ kind: 'internal' }) : Promise.resolve(stored);
    }
    if (command === 'set_retention' && args) {
      stored = args.retention;
      return Promise.resolve(null);
    }
    return Promise.reject(new Error(`unexpected ${command}`));
  });
}

function renderSettings() {
  const onTryAnimations = vi.fn();
  const result = render(
    <ToastProvider>
      <Settings onTryAnimations={onTryAnimations} />
    </ToastProvider>,
  );
  return { ...result, onTryAnimations };
}

beforeEach(() => {
  invoke.mockReset();
  backend();
});

describe('Settings', () => {
  it('shows the six groups in order', () => {
    setLanguagePreference('en');
    renderSettings();
    expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
      'General',
      'Vie',
      'Sound and notifications',
      'Animations',
      'History and storage',
      'Accessibility',
    ]);
  });

  it('changes the language from the General group', async () => {
    renderSettings();
    await userEvent.click(screen.getByRole('button', { name: /^Dil / }));
    await userEvent.click(screen.getByRole('option', { name: 'English' }));
    expect(getLanguagePreference()).toBe('en');
    expect(screen.getByRole('heading', { name: 'General' })).toBeInTheDocument();
  });

  it('edits the nickname, previews it in the bubble and stores the cleaned form', async () => {
    setLanguagePreference('en');
    renderSettings();
    const field = screen.getByRole('textbox', { name: 'What should Vie call you?' });
    expect(field).toHaveValue(DEFAULT_NICKNAME);
    await userEvent.clear(field);
    await userEvent.type(field, '  Ada   Lovelace ');
    expect(getVieSettings().nickname).toBe('Ada Lovelace');
    expect(screen.getByText('Hey Ada Lovelace! Shall we take a look at these?')).toBeVisible();
  });

  it('falls back to the default nickname when the field is left empty', async () => {
    renderSettings();
    const field = screen.getByRole('textbox');
    await userEvent.clear(field);
    expect(field).toHaveValue('');
    fireEvent.blur(field);
    expect(field).toHaveValue(DEFAULT_NICKNAME);
    expect(getVieSettings().nickname).toBe(DEFAULT_NICKNAME);
  });

  it('switches voice and 3D off and picks the activity level', async () => {
    setLanguagePreference('en');
    renderSettings();
    const voiceSwitch = screen.getByRole('switch', { name: /Voice lines/ });
    expect(voiceSwitch).toBeChecked();
    await userEvent.click(voiceSwitch);
    expect(getVieSettings().voice).toBe(false);
    await userEvent.click(screen.getByRole('switch', { name: /Show Vie in 3D/ }));
    expect(getVieSettings().threeD).toBe(false);
    await userEvent.click(screen.getByRole('radio', { name: /Calm/ }));
    expect(getVieSettings().activity).toBe('quiet');
  });

  it('says the system asks for reduced motion (jsdom reports it)', () => {
    setLanguagePreference('en');
    renderSettings();
    const group = screen.getByRole('region', { name: 'Accessibility' });
    expect(
      within(group).getByText('Your system asks for reduced motion, so Vie keeps still.'),
    ).toBeInTheDocument();
  });

  it('sets the master volume (35% by default) and locks it while the voice is off', async () => {
    setLanguagePreference('en');
    renderSettings();
    const volume = screen.getByRole('slider', { name: 'Volume' });
    expect(volume).toHaveValue('35');
    expect(volume).toHaveAttribute('aria-valuetext', '35%');
    fireEvent.change(volume, { target: { value: '60' } });
    expect(getVieSettings().volume).toBe(0.6);
    expect(screen.getByText('60%')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('switch', { name: /Voice lines/ }));
    expect(volume).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Play a sample' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );
    expect(screen.getByText('Turn on voice lines to hear a sample.')).toBeInTheDocument();
  });

  it('plays no sample without recordings and says why', () => {
    setLanguagePreference('en');
    renderSettings();
    expect(screen.getByRole('button', { name: 'Play a sample' })).toHaveAttribute(
      'aria-disabled',
      'true',
    );
    expect(
      screen.getByText('This build has no voice recordings, so Vie stays silent.'),
    ).toBeInTheDocument();
  });

  it('plays a sample only when asked, in the chosen language', async () => {
    setLanguagePreference('en');
    voice.hasVoice.mockReturnValue(true);
    renderSettings();
    expect(voice.previewSpeech).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole('button', { name: 'Play a sample' }));
    expect(voice.previewSpeech).toHaveBeenCalledWith(
      expect.objectContaining({ locale: 'en', line: 'question', enabled: true }),
    );
    // null: another line holds the speaker.
    expect(
      screen.getByText('Another line is playing. Try again when it ends.'),
    ).toBeInTheDocument();
    voice.hasVoice.mockReturnValue(false);
  });

  it('sends the animation previews to the Sessions screen', async () => {
    setLanguagePreference('en');
    const { onTryAnimations } = renderSettings();
    await userEvent.click(screen.getByRole('button', { name: 'Try the animations' }));
    expect(onTryAnimations).toHaveBeenCalledOnce();
  });

  it('reads the stored retention and keeps 30 days without asking', async () => {
    setLanguagePreference('en');
    backend('seven');
    renderSettings();
    const seven = await screen.findByRole('radio', { name: /7 days/ });
    expect(seven).toBeChecked();
    await userEvent.click(screen.getByRole('radio', { name: /30 days/ }));
    expect(invoke).toHaveBeenCalledWith('set_retention', { retention: 'thirty' });
    expect(await screen.findByText('History is now kept for 30 days.')).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /30 days/ })).toBeChecked();
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  });

  it('asks before keeping less, and changes nothing when cancelled', async () => {
    setLanguagePreference('en');
    renderSettings();
    expect(await screen.findByRole('radio', { name: /30 days/ })).toBeChecked();
    await userEvent.click(screen.getByRole('radio', { name: /7 days/ }));
    const dialog = screen.getByRole('alertdialog', { name: 'Keep only the last 7 days?' });
    await userEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(invoke).not.toHaveBeenCalledWith('set_retention', expect.anything());
    expect(screen.getByRole('radio', { name: /30 days/ })).toBeChecked();

    await userEvent.click(screen.getByRole('radio', { name: /7 days/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Keep 7 days' }));
    expect(invoke).toHaveBeenCalledWith('set_retention', { retention: 'seven' });
    expect(await screen.findByText('History is now kept for 7 days.')).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /7 days/ })).toBeChecked();
  });

  it('says when the retention cannot be read and tries again', async () => {
    setLanguagePreference('en');
    backend('thirty', true);
    renderSettings();
    expect(await screen.findByRole('alert')).toHaveTextContent(
      "Couldn't read how long history is kept.",
    );
    expect(screen.getByRole('radio', { name: /7 days/ })).toBeDisabled();
    backend('thirty');
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('radio', { name: /30 days/ })).toBeChecked();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('has no axe violations in Turkish', async () => {
    const { container } = renderSettings();
    await screen.findByRole('radio', { name: /30 gün/, checked: true });
    await expectNoAxeViolations(container);
  });
});
