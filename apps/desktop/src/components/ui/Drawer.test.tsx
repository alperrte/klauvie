import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';

import { expectNoAxeViolations } from '../../test/axe';
import { Drawer, DrawerLayout } from './Drawer';
import { Select } from './Select';

function Counter() {
  const [count, setCount] = useState(0);
  return (
    <button type="button" onClick={() => setCount((value) => value + 1)}>
      sayaç {count}
    </button>
  );
}

function Harness() {
  const [session, setSession] = useState<string | null>(null);
  const [value, setValue] = useState('a');
  return (
    <DrawerLayout
      drawer={
        <Drawer
          open={session !== null}
          onClose={() => setSession(null)}
          title={session ?? ''}
          sessionKey={session ?? ''}
        >
          <Counter />
          <Select
            label="Tür"
            value={value}
            onChange={setValue}
            options={[
              { value: 'a', label: 'Birinci' },
              { value: 'b', label: 'İkinci' },
            ]}
          />
        </Drawer>
      }
    >
      <button type="button" onClick={() => setSession('klauvie')}>
        klauvie aç
      </button>
      <button type="button" onClick={() => setSession('notlar-api')}>
        notlar-api aç
      </button>
    </DrawerLayout>
  );
}

describe('Drawer', () => {
  it('moves focus to the title and is a labelled complementary region', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole('button', { name: 'klauvie aç' }));
    expect(screen.getByRole('complementary', { name: 'klauvie' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { level: 2, name: 'klauvie' })).toHaveFocus();
  });

  it('Esc closes and returns focus to the opener', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const opener = screen.getByRole('button', { name: 'klauvie aç' });
    await user.click(opener);
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('complementary')).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it('the close button closes and returns focus', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const opener = screen.getByRole('button', { name: 'notlar-api aç' });
    await user.click(opener);
    await user.click(screen.getByRole('button', { name: 'Paneli kapat' }));
    expect(screen.queryByRole('complementary')).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it('Esc closes an inner list first, then the drawer', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole('button', { name: 'klauvie aç' }));
    await user.click(screen.getByRole('button', { name: /Tür/ }));
    await user.keyboard('{Escape}');
    expect(screen.getByRole('complementary')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Tür/ })).toHaveFocus();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('complementary')).not.toBeInTheDocument();
  });

  it('resets its content and refocuses the title for another session', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole('button', { name: 'klauvie aç' }));
    await user.click(screen.getByRole('button', { name: 'sayaç 0' }));
    expect(screen.getByRole('button', { name: 'sayaç 1' })).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'notlar-api aç' }));
    expect(screen.getByRole('button', { name: 'sayaç 0' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { level: 2, name: 'notlar-api' })).toHaveFocus();
  });

  it('has no axe violations when open', async () => {
    const user = userEvent.setup();
    const { container } = render(<Harness />);
    await user.click(screen.getByRole('button', { name: 'klauvie aç' }));
    await expectNoAxeViolations(container);
  });
});
