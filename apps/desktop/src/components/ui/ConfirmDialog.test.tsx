import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it, vi } from 'vitest';

import { expectNoAxeViolations } from '../../test/axe';
import { ConfirmDialog } from './ConfirmDialog';

function Harness({ onConfirm = vi.fn() }: { onConfirm?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        open
      </button>
      {open ? (
        <ConfirmDialog
          title="Delete 3?"
          confirmLabel="Delete"
          destructive
          onConfirm={onConfirm}
          onCancel={() => setOpen(false)}
        >
          Three notifications will be removed.
        </ConfirmDialog>
      ) : null}
    </>
  );
}

const dialog = () => screen.queryByRole('alertdialog');

describe('ConfirmDialog', () => {
  it('is named and described, and passes axe', async () => {
    const user = userEvent.setup();
    const { container } = render(<Harness />);
    await user.click(screen.getByRole('button', { name: 'open' }));
    const box = screen.getByRole('alertdialog', { name: 'Delete 3?' });
    expect(box).toHaveAccessibleDescription('Three notifications will be removed.');
    await expectNoAxeViolations(container);
  });

  it('puts focus on the safe button, keeps Tab inside and gives focus back', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const opener = screen.getByRole('button', { name: 'open' });
    await user.click(opener);
    const cancel = screen.getByRole('button', { name: 'Vazgeç' });
    const confirm = screen.getByRole('button', { name: 'Delete' });
    expect(cancel).toHaveFocus();
    await user.tab();
    expect(confirm).toHaveFocus();
    await user.tab();
    expect(cancel).toHaveFocus();
    await user.tab({ shift: true });
    expect(confirm).toHaveFocus();
    await user.click(cancel);
    expect(dialog()).toBeNull();
    expect(opener).toHaveFocus();
  });

  it('cancels with Esc and with a click outside, but not with a click inside', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const opener = screen.getByRole('button', { name: 'open' });
    await user.click(opener);
    await user.click(screen.getByText('Three notifications will be removed.'));
    expect(dialog()).not.toBeNull();
    await user.keyboard('{Escape}');
    expect(dialog()).toBeNull();
    expect(opener).toHaveFocus();

    await user.click(opener);
    const backdrop = dialog()?.parentElement;
    expect(backdrop).toBeTruthy();
    await user.pointer({ keys: '[MouseLeft]', target: backdrop! });
    expect(dialog()).toBeNull();
  });

  it('confirms only on the confirm button', async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} />);
    await user.click(screen.getByRole('button', { name: 'open' }));
    await user.keyboard('{Enter}'); // Enter lands on Cancel, never on the destructive button
    expect(onConfirm).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'open' }));
    await user.click(screen.getByRole('button', { name: 'Delete' }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });
});
