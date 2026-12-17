import { act, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { setLanguagePreference } from '../i18n';
import { expectNoAxeViolations } from '../test/axe';
import { setVieDemoHandler } from './preview';
import type { Speech } from './voice';
import { DEFAULT_NICKNAME, getVieSettings } from './settings';
import { VieSettingsPanel } from './VieSettingsPanel';

// Whether the local (gitignored) recordings exist differs per machine: the test decides.
const voice = vi.hoisted(() => ({
  hasVoice: vi.fn(() => false),
  previewSpeech: vi.fn((): Speech | null => null),
}));
vi.mock('./voice', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./voice')>()),
  hasVoice: voice.hasVoice,
  previewSpeech: voice.previewSpeech,
}));

describe('VieSettingsPanel', () => {
  it('edits the nickname, previews it in the bubble and stores the cleaned form', async () => {
    setLanguagePreference('en');
    render(<VieSettingsPanel />);
    const field = screen.getByRole('textbox', { name: 'What should Vie call you?' });
    expect(field).toHaveValue(DEFAULT_NICKNAME);
    await userEvent.clear(field);
    await userEvent.type(field, '  Ada   Lovelace ');
    expect(getVieSettings().nickname).toBe('Ada Lovelace');
    expect(screen.getByText('Hey Ada Lovelace! Shall we take a look at these?')).toBeVisible();
  });

  it('falls back to the default nickname when the field is left empty', async () => {
    render(<VieSettingsPanel />);
    const field = screen.getByRole('textbox');
    await userEvent.clear(field);
    expect(field).toHaveValue('');
    fireEvent.blur(field);
    expect(field).toHaveValue(DEFAULT_NICKNAME);
    expect(getVieSettings().nickname).toBe(DEFAULT_NICKNAME);
  });

  it('switches voice and 3D off and picks the activity level', async () => {
    setLanguagePreference('en');
    render(<VieSettingsPanel />);
    const voice = screen.getByRole('switch', { name: /Voice lines/ });
    expect(voice).toBeChecked();
    await userEvent.click(voice);
    expect(getVieSettings().voice).toBe(false);
    await userEvent.click(screen.getByRole('switch', { name: /Show Vie in 3D/ }));
    expect(getVieSettings().threeD).toBe(false);
    await userEvent.click(screen.getByRole('radio', { name: /Calm/ }));
    expect(getVieSettings().activity).toBe('quiet');
  });

  it('says the system asks for reduced motion (jsdom reports it)', () => {
    setLanguagePreference('en');
    render(<VieSettingsPanel />);
    expect(
      screen.getByText('Your system asks for reduced motion, so Vie keeps still.'),
    ).toBeInTheDocument();
  });

  it('sets the master volume (35% by default) and locks it while the voice is off', async () => {
    setLanguagePreference('en');
    render(<VieSettingsPanel />);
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
    render(<VieSettingsPanel />);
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
    render(<VieSettingsPanel />);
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

  it('lists every animation and asks the desk Vie to play the one pressed', async () => {
    setLanguagePreference('en');
    render(<VieSettingsPanel />);
    const heart = screen.getByRole('button', { name: 'Heart' });
    // No desk Vie yet: the chips are inert and the panel says where previews play.
    expect(heart).toHaveAttribute('aria-disabled', 'true');
    expect(document.querySelectorAll('.vset-chip')).toHaveLength(22);
    const handler = vi.fn(() => 'started' as const);
    let off = () => {};
    act(() => {
      off = setVieDemoHandler(handler);
    });
    expect(heart).not.toHaveAttribute('aria-disabled');
    await userEvent.click(heart);
    expect(handler).toHaveBeenCalledWith('E01_Heart');
    expect(screen.getByText('Playing: Heart')).toBeInTheDocument();
    handler.mockReturnValueOnce('noRoom' as never);
    await userEvent.click(screen.getByRole('button', { name: 'Dog chase' }));
    expect(screen.getByText(/Not enough room for/)).toBeInTheDocument();
    act(() => off());
    expect(heart).toHaveAttribute('aria-disabled', 'true');
  });

  it('has no axe violations in Turkish', async () => {
    const { container } = render(<VieSettingsPanel />);
    await expectNoAxeViolations(container);
  });
});
