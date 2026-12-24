import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRef } from 'react';
import { expect, it, vi } from 'vitest';

import { Modal } from './Modal';

it('keeps Tab inside when the dialog starts with a group of radios', async () => {
  const user = userEvent.setup();
  const first = createRef<HTMLInputElement>();
  render(
    <>
      <button type="button">outside</button>
      <Modal role="dialog" title="Pick" initialFocus={first} onCancel={vi.fn()}>
        <input ref={first} type="radio" name="where" aria-label="panel" />
        <input type="radio" name="where" aria-label="terminal" />
        <button type="button">save</button>
      </Modal>
    </>,
  );
  await user.click(screen.getByRole('radio', { name: 'terminal' }));
  await user.tab({ shift: true });
  expect(screen.getByRole('button', { name: 'save' })).toHaveFocus();
  await user.tab();
  expect(screen.getByRole('radio', { name: 'panel' })).toHaveFocus();
});
