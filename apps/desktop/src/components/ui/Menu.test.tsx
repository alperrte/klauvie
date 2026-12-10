import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { expectNoAxeViolations } from '../../test/axe';
import { Menu } from './Menu';

const LABELS = [
  'Ayrıntılar',
  'Bu oturumun bildirimleri',
  'Teknik ayrıntılar',
  'Oturum kimliğini kopyala',
];

function setup() {
  const onSelect = vi.fn();
  const onOpenChange = vi.fn();
  const items = LABELS.map((label, index) => ({
    id: String(index),
    label,
    onSelect: () => onSelect(label),
  }));
  const view = render(
    <>
      <Menu label="klauvie oturum eylemleri" items={items} onOpenChange={onOpenChange} />
      <button type="button">sonraki</button>
    </>,
  );
  const trigger = screen.getByRole('button', { name: 'klauvie oturum eylemleri' });
  return { ...view, trigger, onSelect, onOpenChange, user: userEvent.setup() };
}

const item = (name: string) => screen.getByRole('menuitem', { name });

describe('Menu', () => {
  it('opens on click and focuses the first item', async () => {
    const { trigger, user, onOpenChange } = setup();
    expect(trigger).toHaveAttribute('aria-haspopup', 'menu');
    await user.click(trigger);
    expect(trigger).toHaveAttribute('aria-expanded', 'true');
    expect(item('Ayrıntılar')).toHaveFocus();
    expect(onOpenChange).toHaveBeenLastCalledWith(true);
  });

  it('wraps with arrows and supports Home/End', async () => {
    const { trigger, user } = setup();
    await user.click(trigger);
    await user.keyboard('{ArrowUp}');
    expect(item('Oturum kimliğini kopyala')).toHaveFocus();
    await user.keyboard('{ArrowDown}');
    expect(item('Ayrıntılar')).toHaveFocus();
    await user.keyboard('{End}');
    expect(item('Oturum kimliğini kopyala')).toHaveFocus();
    await user.keyboard('{Home}');
    expect(item('Ayrıntılar')).toHaveFocus();
  });

  it('Esc closes and returns focus to the trigger', async () => {
    const { trigger, user, onOpenChange } = setup();
    await user.click(trigger);
    await user.keyboard('{Escape}');
    expect(trigger).toHaveAttribute('aria-expanded', 'false');
    expect(trigger).toHaveFocus();
    expect(onOpenChange).toHaveBeenLastCalledWith(false);
  });

  it('Tab closes the menu', async () => {
    const { trigger, user } = setup();
    await user.click(trigger);
    await user.tab();
    expect(trigger).toHaveAttribute('aria-expanded', 'false');
    expect(screen.getByRole('button', { name: 'sonraki' })).toHaveFocus();
  });

  it('Enter runs the item, closes and returns focus', async () => {
    const { trigger, user, onSelect } = setup();
    await user.click(trigger);
    await user.keyboard('{ArrowDown}{ArrowDown}{Enter}');
    expect(onSelect).toHaveBeenCalledWith('Teknik ayrıntılar');
    expect(trigger).toHaveAttribute('aria-expanded', 'false');
    expect(trigger).toHaveFocus();
  });

  it('opens from the keyboard with ArrowDown', async () => {
    const { trigger, user } = setup();
    trigger.focus();
    await user.keyboard('{ArrowDown}');
    expect(item('Ayrıntılar')).toHaveFocus();
  });

  it('has no axe violations when open', async () => {
    const { trigger, user, container } = setup();
    await user.click(trigger);
    await expectNoAxeViolations(container);
  });
});
