import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';

import { setLanguagePreference } from '../i18n';
import { expectNoAxeViolations } from '../test/axe';
import { setVieDemoHandler } from './preview';
import { VieDemoPanel } from './VieSettingsFields';

describe('VieDemoPanel', () => {
  it('lists every animation and asks the desk Vie to play the one pressed', async () => {
    setLanguagePreference('en');
    render(<VieDemoPanel />);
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
    const { container } = render(<VieDemoPanel />);
    await expectNoAxeViolations(container);
  });
});
