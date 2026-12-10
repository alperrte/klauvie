import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Activity, Eye, Hourglass, Layers } from 'lucide-react';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';

import { expectNoAxeViolations } from '../../test/axe';
import { SegmentedNav, type SegmentItem } from './SegmentedNav';

type C = 'all' | 'waiting' | 'review' | 'activity';
const ITEMS: SegmentItem<C>[] = [
  { value: 'all', label: 'Tümü', shortLabel: 'Tümü', icon: Layers, accent: 'primary', count: 7 },
  {
    value: 'waiting',
    label: 'Seni bekleyenler',
    shortLabel: 'Bekleyen',
    icon: Hourglass,
    accent: 'warning',
    count: 2,
    highlightCount: true,
  },
  {
    value: 'review',
    label: 'İncelemeye hazır',
    shortLabel: 'İnceleme',
    icon: Eye,
    accent: 'review',
    count: 0,
    highlightCount: true,
  },
  {
    value: 'activity',
    label: 'Etkinlik',
    shortLabel: 'Etkinlik',
    icon: Activity,
    accent: 'active',
    count: 5,
  },
];

function Harness() {
  const [value, setValue] = useState<C>('all');
  return <SegmentedNav items={ITEMS} value={value} onChange={setValue} />;
}

const radio = (name: RegExp) => screen.getByRole('radio', { name });

describe('SegmentedNav', () => {
  it('is a labelled radiogroup with full names and counts', () => {
    render(<Harness />);
    expect(screen.getByRole('radiogroup', { name: 'Oturum kategorisi' })).toBeInTheDocument();
    expect(radio(/^Seni bekleyenler, 2 oturum$/)).toHaveAttribute(
      'title',
      'Seni bekleyenler, 2 oturum',
    );
    expect(radio(/^Tümü/)).toHaveAttribute('aria-checked', 'true');
  });

  it('keeps a single Tab stop on the selected item', () => {
    render(<Harness />);
    const tabbable = screen.getAllByRole('radio').filter((element) => element.tabIndex === 0);
    expect(tabbable).toEqual([radio(/^Tümü/)]);
  });

  it('arrows select and wrap; Home/End jump', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    radio(/^Tümü/).focus();
    await user.keyboard('{ArrowRight}');
    expect(radio(/^Seni bekleyenler/)).toHaveAttribute('aria-checked', 'true');
    expect(radio(/^Seni bekleyenler/)).toHaveFocus();
    await user.keyboard('{ArrowLeft}{ArrowLeft}');
    expect(radio(/^Etkinlik/)).toHaveAttribute('aria-checked', 'true');
    await user.keyboard('{ArrowDown}');
    expect(radio(/^Tümü/)).toHaveAttribute('aria-checked', 'true');
    await user.keyboard('{End}');
    expect(radio(/^Etkinlik/)).toHaveFocus();
    await user.keyboard('{Home}');
    expect(radio(/^Tümü/)).toHaveFocus();
    expect(radio(/^Tümü/).tabIndex).toBe(0);
  });

  it('selects on click', async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(radio(/^İncelemeye hazır/));
    expect(radio(/^İncelemeye hazır/)).toHaveAttribute('aria-checked', 'true');
  });

  it('highlights a waiting count only when it is above zero', () => {
    render(<Harness />);
    expect(radio(/^Seni bekleyenler/).querySelector('.seg-count-waiting')).not.toBeNull();
    expect(radio(/^İncelemeye hazır/).querySelector('.seg-count-waiting')).toBeNull();
  });

  it('has no axe violations', async () => {
    const { container } = render(<Harness />);
    await expectNoAxeViolations(container);
  });
});
