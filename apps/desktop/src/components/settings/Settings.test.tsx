import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { setLanguagePreference, getLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
import type { Speech } from '../../vie/voice';
import { DEFAULT_NICKNAME, getVieSettings } from '../../vie/settings';
import { ToastProvider } from '../ui';
import { SETTINGS_SECTIONS, type SettingsSection } from './sections';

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
const { useTrust } = await import('../integrations/useTrust');
const { useUpdates } = await import('../../api/useUpdates');

/** What the backend answers to a request to delete the history. */
let forgotten = { affected: 2, complete: true };

/** The stored retention; `set_retention` changes it, `fail` makes reads reject. */
function backend(initial: 'seven' | 'thirty' = 'thirty', fail = false) {
  let stored = initial;
  let notices = true;
  let version = 0;
  type Args = { retention?: 'seven' | 'thirty'; enabled?: boolean };
  invoke.mockImplementation((command: string, args?: Args) => {
    if (command === 'retention') {
      return fail ? Promise.reject({ kind: 'internal' }) : Promise.resolve(stored);
    }
    if (command === 'usage_limits') {
      return fail
        ? Promise.reject({ kind: 'internal' })
        : Promise.resolve({ revision: '1', notices, providers: [] });
    }
    if (command === 'set_usage_notices' && args?.enabled !== undefined) {
      notices = args.enabled;
      return Promise.resolve(null);
    }
    if (command === 'set_retention' && args?.retention) {
      stored = args.retention;
      return Promise.resolve(null);
    }
    if (command === 'app_info') {
      version += 1;
      return fail
        ? Promise.reject({ kind: 'internal' })
        : Promise.resolve({
            version: `0.1.${version}`,
            channel: 'development',
            updates: 'development',
            license: 'MIT License',
          });
    }
    if (command === 'open_project_page') return Promise.reject({ kind: 'pageNotOpened' });
    if (command === 'third_party_notices') return Promise.resolve('react 19 - MIT');
    if (command === 'forget_sessions') return Promise.resolve(forgotten);
    return Promise.reject(new Error(`unexpected ${command}`));
  });
}

function renderSettings(initial: SettingsSection = 'general') {
  const onTryAnimations = vi.fn();
  function Host() {
    const [section, setSection] = useState(initial);
    return (
      <Settings
        section={section}
        onSection={setSection}
        trust={useTrust()}
        updates={useUpdates()}
        onRestartSetup={() => Promise.resolve()}
        onTryAnimations={onTryAnimations}
      />
    );
  }
  const result = render(
    <ToastProvider>
      <Host />
    </ToastProvider>,
  );
  return { ...result, onTryAnimations };
}

beforeEach(() => {
  invoke.mockReset();
  forgotten = { affected: 2, complete: true };
  backend();
});

describe('Settings', () => {
  it('lists the six sections in order and shows one at a time', async () => {
    setLanguagePreference('en');
    renderSettings();
    const list = screen.getByRole('navigation', { name: 'Settings sections' });
    const names = within(list)
      .getAllByRole('button')
      .map((b) => b.textContent);
    expect(names).toEqual([
      'General',
      'Vie and personalization',
      'Notifications',
      'Integrations',
      'Privacy and data',
      'About',
    ]);
    for (const name of names) {
      const item = within(list).getByRole('button', { name: name ?? '' });
      await userEvent.click(item);
      expect(item).toHaveAttribute('aria-current', 'true');
      expect(within(list).getAllByRole('button', { current: true })).toHaveLength(1);
      expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
        name,
      ]);
    }
  });

  it('turns plan limit notices off and on, and offers a retry when the setting is unreadable', async () => {
    const { unmount } = renderSettings('notifications');
    const toggle = screen.getByRole('switch', { name: /^Plan limiti bildirimleri/ });
    expect(toggle).toBeDisabled();
    await waitFor(() => expect(toggle).toBeEnabled());
    expect(toggle).toBeChecked();
    await userEvent.click(toggle);
    expect(invoke).toHaveBeenCalledWith('set_usage_notices', { enabled: false });
    await waitFor(() => expect(toggle).not.toBeChecked());
    unmount();

    backend('thirty', true);
    renderSettings('notifications');
    expect(await screen.findByText(/Bu ayar okunamadı/)).toBeInTheDocument();
    expect(screen.getByRole('switch', { name: /^Plan limiti bildirimleri/ })).toBeDisabled();
  });

  it('changes the language from the General section', async () => {
    renderSettings();
    await userEvent.click(screen.getByRole('button', { name: /^Dil / }));
    await userEvent.click(screen.getByRole('option', { name: 'English' }));
    expect(getLanguagePreference()).toBe('en');
    expect(screen.getByRole('heading', { name: 'General' })).toBeInTheDocument();
  });

  it('edits the nickname, previews it in the bubble and stores the cleaned form', async () => {
    setLanguagePreference('en');
    renderSettings('vie');
    const field = screen.getByRole('textbox', { name: 'What should Vie call you?' });
    expect(field).toHaveValue(DEFAULT_NICKNAME);
    await userEvent.clear(field);
    await userEvent.type(field, '  Ada   Lovelace ');
    expect(getVieSettings().nickname).toBe('Ada Lovelace');
    expect(screen.getByText('Hey Ada Lovelace! Shall we take a look at these?')).toBeVisible();
  });

  it('falls back to the default nickname when the field is left empty', async () => {
    renderSettings('vie');
    const field = screen.getByRole('textbox');
    await userEvent.clear(field);
    expect(field).toHaveValue('');
    fireEvent.blur(field);
    expect(field).toHaveValue(DEFAULT_NICKNAME);
    expect(getVieSettings().nickname).toBe(DEFAULT_NICKNAME);
  });

  it('switches voice and 3D off and picks the activity level', async () => {
    setLanguagePreference('en');
    renderSettings('notifications');
    const voiceSwitch = screen.getByRole('switch', { name: /Voice lines/ });
    expect(voiceSwitch).toBeChecked();
    await userEvent.click(voiceSwitch);
    expect(getVieSettings().voice).toBe(false);
    await userEvent.click(screen.getByRole('button', { name: 'Vie and personalization' }));
    await userEvent.click(screen.getByRole('switch', { name: /Show Vie in 3D/ }));
    expect(getVieSettings().threeD).toBe(false);
    await userEvent.click(screen.getByRole('radio', { name: /Calm/ }));
    expect(getVieSettings().activity).toBe('quiet');
  });

  it('says the system asks for reduced motion (jsdom reports it)', () => {
    setLanguagePreference('en');
    renderSettings();
    const group = screen.getByRole('region', { name: 'General' });
    expect(
      within(group).getByText('Your system asks for reduced motion, so Vie keeps still.'),
    ).toBeInTheDocument();
  });

  it('sets the master volume (35% by default) and locks it while the voice is off', async () => {
    setLanguagePreference('en');
    renderSettings('notifications');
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

  it('silences one topic, keeps it across voice off and on, and never turns the voice on', async () => {
    setLanguagePreference('en');
    renderSettings('notifications');
    const topics = within(screen.getByRole('group', { name: 'When Vie speaks' }));
    const limits = topics.getByRole('switch', { name: 'Plan limits' });
    expect(topics.getAllByRole('switch')).toHaveLength(4);
    await userEvent.click(limits);
    expect(getVieSettings()).toMatchObject({ voice: true, voiceLimits: false, voiceReviews: true });

    const master = screen.getByRole('switch', { name: /Voice lines/ });
    await userEvent.click(master);
    for (const topic of topics.getAllByRole('switch')) expect(topic).toBeDisabled();
    expect(getVieSettings()).toMatchObject({ voice: false, voiceReviews: true });
    await userEvent.click(master);
    expect(limits).toBeEnabled();
    expect(limits).not.toBeChecked();
  });

  it('plays no sample without recordings and says why', () => {
    setLanguagePreference('en');
    renderSettings('notifications');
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
    renderSettings('notifications');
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
    const { onTryAnimations } = renderSettings('vie');
    await userEvent.click(screen.getByRole('button', { name: 'Try the animations' }));
    expect(onTryAnimations).toHaveBeenCalledOnce();
  });

  it('reads the stored retention and keeps 30 days without asking', async () => {
    setLanguagePreference('en');
    backend('seven');
    renderSettings('privacy');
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
    renderSettings('privacy');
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
    renderSettings('privacy');
    const alert = await screen.findByText(/Couldn't read how long history is kept\./);
    expect(alert).toHaveAttribute('role', 'alert');
    expect(screen.getByRole('radio', { name: /7 days/ })).toBeDisabled();
    backend('thirty');
    await userEvent.click(within(alert).getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('radio', { name: /30 days/ })).toBeChecked();
    expect(alert).not.toBeInTheDocument();
  });

  it('leads from the notifications to the approvals that decide about them', async () => {
    setLanguagePreference('en');
    renderSettings('notifications');
    await userEvent.click(screen.getByRole('button', { name: 'Open Integrations' }));
    expect(screen.getByRole('heading', { level: 2, name: 'Integrations' })).toBeVisible();
  });

  it('deletes the finished sessions only after the permanent delete was confirmed', async () => {
    setLanguagePreference('en');
    renderSettings('privacy');
    const open = screen.getByRole('button', { name: 'Clear history' });
    expect(open).toHaveAccessibleDescription(
      /Open sessions, your settings and your approvals stay/,
    );
    await userEvent.click(open);
    const dialog = screen.getByRole('alertdialog', { name: 'Clear the whole history?' });
    expect(dialog).toHaveTextContent('This can’t be undone.');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(invoke).not.toHaveBeenCalledWith('forget_sessions', expect.anything());

    await userEvent.click(open);
    await userEvent.click(
      within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Clear history' }),
    );
    expect(invoke).toHaveBeenCalledWith('forget_sessions', { target: { kind: 'history' } });
    expect(await screen.findByText('Deleted 2 sessions.')).toBeInTheDocument();
    expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
  });

  it('says when there was no history to delete', async () => {
    setLanguagePreference('en');
    forgotten = { affected: 0, complete: true };
    renderSettings('privacy');
    await userEvent.click(screen.getByRole('button', { name: 'Clear history' }));
    await userEvent.click(
      within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Clear history' }),
    );
    expect(
      await screen.findByText('There are no finished sessions to delete.'),
    ).toBeInTheDocument();
  });

  it('shows this copy and its license, and reads the notices only when asked', async () => {
    setLanguagePreference('en');
    renderSettings('about');
    expect(screen.getByRole('heading', { name: 'Klauvie' })).toBeVisible();
    expect(screen.getByText('Your little coding buddy.')).toBeVisible();
    expect(await screen.findByText('0.1.1')).toBeVisible();
    expect(screen.getByText('In development, not published')).toBeVisible();
    expect(screen.getByText('MIT License')).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith('check_for_updates', undefined);
    expect(invoke).not.toHaveBeenCalledWith('third_party_notices');
    const toggle = screen.getByRole('button', { name: 'Show licenses' });
    await userEvent.click(toggle);
    const notices = await screen.findByRole('region', { name: 'Third-party licenses' });
    expect(notices).toHaveTextContent('react 19 - MIT');
    expect(notices).toHaveAttribute('tabindex', '0');
    expect(toggle).toHaveAccessibleName('Hide licenses');
    expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await userEvent.click(toggle);
    expect(notices).not.toBeInTheDocument();
  });

  it('names the page to open and says when the browser did not start', async () => {
    setLanguagePreference('en');
    renderSettings('about');
    for (const [name, page] of [
      ['Release notes', 'releaseNotes'],
      ['GitHub repository', 'repository'],
      ['Report a problem', 'newIssue'],
    ] as const) {
      await userEvent.click(screen.getByRole('button', { name }));
      expect(invoke).toHaveBeenLastCalledWith('open_project_page', { page });
    }
    expect(await screen.findAllByText(/The browser couldn't be started\./)).not.toHaveLength(0);
  });

  it('offers a retry when the version cannot be read', async () => {
    setLanguagePreference('en');
    backend('thirty', true);
    renderSettings('about');
    const alert = await screen.findByText(/Couldn't read this information\./);
    backend();
    await userEvent.click(within(alert).getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('0.1.1')).toBeVisible();
  });

  it.each(SETTINGS_SECTIONS)('has no axe violations in Turkish: %s', async (section) => {
    const { container } = renderSettings(section);
    if (section === 'privacy') {
      await screen.findByRole('radio', { name: /30 gün/, checked: true });
    }
    if (section === 'about') await screen.findByText('MIT License');
    await expectNoAxeViolations(container);
  });
});
