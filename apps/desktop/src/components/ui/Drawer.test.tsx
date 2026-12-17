import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { afterEach, describe, expect, it } from 'vitest';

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

describe('Drawer entrance', () => {
  it('comes from the side by default and drops down when asked (the centre, under the bell)', () => {
    const { rerender } = render(
      <Drawer open onClose={() => {}} title="Panel">
        içerik
      </Drawer>,
    );
    expect(screen.getByRole('complementary', { name: 'Panel' })).toHaveAttribute(
      'data-enter',
      'side',
    );
    rerender(
      <Drawer open onClose={() => {}} title="Panel" enter="down">
        içerik
      </Drawer>,
    );
    expect(screen.getByRole('complementary', { name: 'Panel' })).toHaveAttribute(
      'data-enter',
      'down',
    );
  });
});

describe('Drawer resize', () => {
  const KEY = 'test.drawerWidth';
  const resizable = () =>
    render(
      <Drawer
        open
        onClose={() => {}}
        title="Bildirimler"
        sessionKey="history"
        resize={{ storageKey: KEY, label: 'Paneli boyutlandır' }}
      >
        <p>içerik</p>
      </Drawer>,
    );
  afterEach(() => window.localStorage.clear());

  it('has no handle unless asked', () => {
    render(
      <Drawer open onClose={() => {}} title="x" sessionKey="x">
        <p>içerik</p>
      </Drawer>,
    );
    expect(screen.queryByRole('separator')).not.toBeInTheDocument();
  });

  it('is a focusable vertical separator that resizes from the keyboard and keeps the width', async () => {
    const user = userEvent.setup();
    const { unmount } = resizable();
    const handle = screen.getByRole('separator', { name: 'Paneli boyutlandır' });
    expect(handle).toHaveAttribute('aria-orientation', 'vertical');
    expect(handle).toHaveAttribute('aria-valuenow', '400');
    expect(handle).toHaveAttribute('aria-valuemin', '360');
    expect(handle).toHaveAttribute('aria-valuemax', '720');
    handle.focus();
    await user.keyboard('{ArrowLeft}');
    expect(handle).toHaveAttribute('aria-valuenow', '416');
    expect(screen.getByRole('complementary')).toHaveStyle({ width: '416px' });
    await user.keyboard('{End}');
    expect(handle).toHaveAttribute('aria-valuenow', '720');
    await user.keyboard('{Home}');
    expect(handle).toHaveAttribute('aria-valuenow', '360');
    await user.keyboard('{ArrowRight}');
    expect(handle).toHaveAttribute('aria-valuenow', '360');
    expect(window.localStorage.getItem(KEY)).toBe('360');
    unmount();
    resizable();
    expect(screen.getByRole('separator')).toHaveAttribute('aria-valuenow', '360');
  });

  it('follows a drag of the left edge, within bounds, and stores only the final width', () => {
    resizable();
    const handle = screen.getByRole('separator');
    fireEvent.pointerDown(handle, { button: 0, pointerId: 1, clientX: 500 });
    fireEvent.pointerMove(handle, { pointerId: 1, clientX: 450 });
    expect(handle).toHaveAttribute('aria-valuenow', '450');
    expect(window.localStorage.getItem(KEY)).toBeNull();
    fireEvent.pointerMove(handle, { pointerId: 1, clientX: -2000 });
    expect(handle).toHaveAttribute('aria-valuenow', '720');
    fireEvent.pointerUp(handle, { pointerId: 1, clientX: -2000 });
    expect(window.localStorage.getItem(KEY)).toBe('720');
    fireEvent.pointerMove(handle, { pointerId: 1, clientX: 900 });
    expect(handle).toHaveAttribute('aria-valuenow', '720');
  });

  it('ignores a stored width that is not a plain number', () => {
    window.localStorage.setItem(KEY, '1e9');
    resizable();
    expect(screen.getByRole('separator')).toHaveAttribute('aria-valuenow', '400');
  });

  it('has no axe violations with the handle', async () => {
    const { container } = resizable();
    await expectNoAxeViolations(container);
  });
});
