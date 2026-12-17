import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { setLanguagePreference } from '../../i18n';
import { expectNoAxeViolations } from '../../test/axe';
import { Select, type SelectOption } from './Select';

type V = 'all' | 'claude' | 'codex' | 'izin';
const OPTIONS: SelectOption<V>[] = [
  { value: 'all', label: 'Tüm sağlayıcılar', count: 10, separatorAfter: true },
  { value: 'claude', label: 'Claude Code', count: 7 },
  { value: 'codex', label: 'Codex', count: 3 },
  { value: 'izin', label: 'İzin türü', count: 1 },
];

interface HarnessProps {
  onChange?: (value: V) => void;
  options?: SelectOption<V>[];
  disabled?: boolean;
}

function Harness({ onChange = () => {}, options = OPTIONS, disabled = false }: HarnessProps) {
  const [value, setValue] = useState<V>('all');
  return (
    <>
      <Select
        label="Sağlayıcı"
        options={options}
        value={value}
        disabled={disabled}
        formatCount={(n) => `${n} oturum`}
        onChange={(next) => {
          setValue(next);
          onChange(next);
        }}
      />
      <button type="button">sonraki</button>
    </>
  );
}

const trigger = () => screen.getByRole('button', { name: /Sağlayıcı/ });
const option = (name: RegExp) => screen.getByRole('option', { name });

describe('Select', () => {
  it('names the trigger with field and value', () => {
    render(<Harness />);
    expect(trigger()).toHaveAccessibleName('Sağlayıcı Tüm sağlayıcılar');
    expect(trigger()).toHaveAttribute('aria-haspopup', 'listbox');
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');
  });

  it.each(['{Enter}', ' ', '{ArrowDown}', '{ArrowUp}'])(
    'opens with %s and focuses the selected option',
    async (key) => {
      const user = userEvent.setup();
      render(<Harness />);
      trigger().focus();
      await user.keyboard(key);
      expect(trigger()).toHaveAttribute('aria-expanded', 'true');
      expect(option(/Tüm sağlayıcılar/)).toHaveFocus();
    },
  );

  it('moves with arrows, stopping at the ends, and jumps with Home/End', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(trigger());
    await user.keyboard('{ArrowUp}');
    expect(option(/Tüm/)).toHaveFocus();
    await user.keyboard('{ArrowDown}{ArrowDown}');
    expect(option(/^Codex/)).toHaveFocus();
    await user.keyboard('{End}{ArrowDown}');
    expect(option(/İzin/)).toHaveFocus();
    await user.keyboard('{Home}');
    expect(option(/Tüm/)).toHaveFocus();
  });

  it('typeahead uses Turkish lower-casing and cycles on a repeated letter', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(trigger());
    await user.keyboard('i');
    expect(option(/İzin/)).toHaveFocus();
    // Letters typed within 500 ms form one search string; wait for the buffer to clear.
    await new Promise((done) => setTimeout(done, 600));
    await user.keyboard('c');
    expect(option(/Claude/)).toHaveFocus();
    await user.keyboard('c');
    expect(option(/^Codex/)).toHaveFocus();
  });

  it('Enter selects, closes, returns focus and announces', async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    render(<Harness onChange={onChange} />);
    await user.click(trigger());
    await user.keyboard('{ArrowDown}{Enter}');
    expect(onChange).toHaveBeenCalledWith('claude');
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');
    expect(trigger()).toHaveFocus();
    expect(trigger()).toHaveAccessibleName('Sağlayıcı Claude Code');
    expect(screen.getByText('Claude Code seçildi')).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole('listbox')).not.toBeInTheDocument());
  });

  it('marks the selected option and reads counts as text', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(trigger());
    expect(option(/Tüm sağlayıcılar/)).toHaveAttribute('aria-selected', 'true');
    expect(option(/Tüm sağlayıcılar/)).toHaveAccessibleName(/10 oturum/);
    expect(option(/Claude Code/)).toHaveAttribute('aria-selected', 'false');
  });

  it('Esc closes without selecting, returns focus and consumes the key', async () => {
    const onChange = vi.fn();
    const seen: boolean[] = [];
    const outer = (event: KeyboardEvent) => {
      if (event.key === 'Escape') seen.push(event.defaultPrevented);
    };
    const user = userEvent.setup();
    render(<Harness onChange={onChange} />);
    document.addEventListener('keydown', outer);
    await user.click(trigger());
    await user.keyboard('{ArrowDown}{Escape}');
    document.removeEventListener('keydown', outer);
    expect(onChange).not.toHaveBeenCalled();
    expect(trigger()).toHaveFocus();
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');
    expect(seen).toEqual([true]);
  });

  it('Tab closes and lets focus move on', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(trigger());
    await user.tab();
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');
    expect(screen.getByRole('button', { name: 'sonraki' })).toHaveFocus();
  });

  it('closes on an outside pointer down without changing the value', async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    render(<Harness onChange={onChange} />);
    await user.click(trigger());
    await user.click(document.body);
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');
    expect(onChange).not.toHaveBeenCalled();
  });

  it('selects with a pointer click', async () => {
    const onChange = vi.fn();
    const user = userEvent.setup();
    render(<Harness onChange={onChange} />);
    await user.click(trigger());
    await user.click(option(/^Codex/));
    expect(onChange).toHaveBeenCalledWith('codex');
  });

  it('stays focusable but inert when disabled', async () => {
    const user = userEvent.setup();
    render(<Harness disabled />);
    expect(trigger()).toHaveAttribute('aria-disabled', 'true');
    await user.click(trigger());
    trigger().focus();
    await user.keyboard('{ArrowDown}');
    expect(trigger()).toHaveFocus();
    expect(trigger()).toHaveAttribute('aria-expanded', 'false');
  });

  it('shows the empty message when there are no options', async () => {
    const user = userEvent.setup();
    render(<Harness options={[]} />);
    await user.click(trigger());
    expect(screen.getByText('Seçilebilecek değer yok.')).toBeInTheDocument();
    await user.keyboard('{Escape}');
    expect(trigger()).toHaveFocus();
  });

  it('has no axe violations open or closed', async () => {
    const user = userEvent.setup();
    const { container } = render(<Harness />);
    await expectNoAxeViolations(container);
    await user.click(trigger());
    await expectNoAxeViolations(container);
  });

  // The language picker is a Select: after switching to English, the announcement must not stay
  // in the language that was active when the option was chosen.
  it('announces the choice in the current language after the language changes', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(trigger());
    await user.keyboard('{ArrowDown}{Enter}');
    expect(screen.getByText('Claude Code seçildi')).toBeInTheDocument();
    try {
      act(() => setLanguagePreference('en'));
      expect(screen.getByText('Claude Code selected')).toBeInTheDocument();
      expect(screen.queryByText('Claude Code seçildi')).not.toBeInTheDocument();
    } finally {
      act(() => setLanguagePreference('tr'));
    }
  });
});
