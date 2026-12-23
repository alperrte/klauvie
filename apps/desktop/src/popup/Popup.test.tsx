import { act, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';

import type { CenterKind, PopupView } from '../api/types';
import { setLanguagePreference } from '../i18n';
import { expectNoAxeViolations } from '../test/axe';
import { Popup } from './Popup';

function view(overrides: Partial<PopupView> = {}): PopupView {
  return {
    id: '12',
    limit: null,
    priority: 'p1',
    kind: 'question',
    provider: 'claude',
    project: 'klauvie',
    more: 0,
    ...overrides,
  };
}

function setup(popup: PopupView) {
  const handlers = {
    onOpen: vi.fn(),
    onGo: vi.fn(() => Promise.resolve()),
    onClose: vi.fn(),
    onHold: vi.fn(),
  };
  const utils = render(<Popup view={popup} {...handlers} />);
  return { ...utils, ...handlers };
}

describe('Popup', () => {
  it('names the kind, the provider and the project in Turkish', () => {
    setup(view());
    expect(screen.getByText('Claude Code bir soru soruyor')).toBeInTheDocument();
    expect(screen.getByText('klauvie')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toBeInTheDocument();
  });

  it('uses the same facts in English', () => {
    setLanguagePreference('en');
    setup(view({ kind: 'permission', provider: 'codex' }));
    expect(screen.getByText('Codex is asking for permission')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Open notification' })).toBeInTheDocument();
  });

  it('is a status, not an alert, for a review (p2) and never claims success', () => {
    setLanguagePreference('en');
    const kinds: CenterKind[] = ['question', 'permission', 'otherAttention', 'readyToReview'];
    for (const kind of kinds) {
      const { container, unmount } = setup(view({ kind, priority: 'p2' }));
      expect(screen.getByRole('status')).toBeInTheDocument();
      expect(container.textContent ?? '').not.toMatch(/\b(done|completed|finished|success)/i);
      unmount();
    }
    setLanguagePreference('tr');
    const { container } = setup(view({ kind: 'readyToReview', priority: 'p2' }));
    expect(container.textContent ?? '').toContain('incelemeye hazır');
    expect(container.textContent ?? '').not.toMatch(/tamamland|bitti|başarı/i);
  });

  it('shows a plan limit with what is left and when it resets, and only opens the app', async () => {
    const limit = {
      kind: 'limitWarning',
      provider: 'codex',
      account: null,
      periodMinutes: 300,
      used: 9150,
      resetsAt: Date.now() + 84 * 60_000,
    } as const;
    const popup = view({
      id: 'limit-5',
      priority: 'p2',
      kind: 'limitWarning',
      provider: 'codex',
      project: null,
      limit,
    });
    const { container, unmount } = setup(popup);
    expect(screen.getByRole('status')).toHaveTextContent('Codex limiti azalıyor');
    expect(screen.getByText('5 saatlik limit: %8 kaldı')).toBeInTheDocument();
    expect(screen.getByText('1 sa 24 dk sonra yenilenir')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: "Klauvie'yi aç" })).toBeInTheDocument();
    await expectNoAxeViolations(container);
    unmount();
    setLanguagePreference('en');
    setup({
      ...popup,
      kind: 'limitReached',
      limit: { ...limit, kind: 'limitReached', used: 10_000 },
    });
    expect(screen.getByText('Codex limit is used up')).toBeInTheDocument();
    expect(screen.getByText('5-hour limit: 0% left')).toBeInTheDocument();
  });

  it('renders no project line without a project', () => {
    setup(view({ project: null }));
    expect(screen.queryByText('klauvie')).not.toBeInTheDocument();
  });

  it('shows how many more are waiting, with the plural of the language', () => {
    setLanguagePreference('en');
    const { rerender } = setup(view({ more: 3 }));
    expect(screen.getByText('+3 more waiting')).toBeInTheDocument();
    rerender(
      <Popup
        view={view({ more: 0 })}
        onOpen={vi.fn()}
        onGo={vi.fn()}
        onClose={vi.fn()}
        onHold={vi.fn()}
      />,
    );
    expect(screen.queryByText(/more waiting/)).not.toBeInTheDocument();
  });

  it('opens and closes through the callbacks only', async () => {
    const user = userEvent.setup();
    const { onOpen, onClose } = setup(view());
    await user.click(screen.getByRole('button', { name: 'Bildirimi aç' }));
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: "Popup'ı kapat" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  describe('go to session', () => {
    const goButton = () => screen.getByRole('button', { name: 'Oturuma git' });

    it('goes once, says it is looking, and keeps waiting for the backend to close it', async () => {
      const user = userEvent.setup();
      const { onGo, onOpen, onClose, container } = setup(view());
      let shown = () => {};
      onGo.mockReturnValue(new Promise<void>((resolve) => (shown = resolve)));
      await user.click(goButton());
      await user.click(goButton());
      await user.click(screen.getByRole('button', { name: 'Bildirimi aç' }));
      expect(onGo).toHaveBeenCalledTimes(1);
      expect(onOpen).not.toHaveBeenCalled();
      expect(screen.getByRole('status')).toHaveTextContent('VS Code’da aranıyor…');
      await expectNoAxeViolations(container);
      // The popup can always be closed, and never claims anything by itself.
      await user.click(screen.getByRole('button', { name: "Popup'ı kapat" }));
      expect(onClose).toHaveBeenCalledTimes(1);
      await act(async () => shown());
      expect(goButton()).toHaveAttribute('aria-disabled', 'true');
    });

    it('says why the session was not shown and lets the user try again', async () => {
      const user = userEvent.setup();
      const { onGo, onOpen, container } = setup(view());
      onGo.mockRejectedValueOnce({ kind: 'session', reason: 'noBridge' });
      await user.click(goButton());
      expect(await screen.findByRole('alert')).toHaveTextContent(/Klauvie eklentisi yok/);
      await expectNoAxeViolations(container);
      await user.click(screen.getByRole('button', { name: 'Bildirimi aç' }));
      expect(onOpen).toHaveBeenCalledTimes(1);
      await user.click(goButton());
      expect(onGo).toHaveBeenCalledTimes(2);
      expect(screen.queryByText(/Klauvie eklentisi yok/)).not.toBeInTheDocument();
    });

    it('is not offered for a plan limit, which has no session', () => {
      setup(
        view({
          id: 'limit-5',
          kind: 'limitWarning',
          project: null,
          limit: {
            kind: 'limitWarning',
            provider: 'claude',
            account: null,
            periodMinutes: 300,
            used: 9150,
            resetsAt: null,
          },
        }),
      );
      expect(screen.queryByRole('button', { name: 'Oturuma git' })).not.toBeInTheDocument();
    });
  });

  it('holds while the pointer is over it and releases when it leaves', async () => {
    const user = userEvent.setup();
    const { onHold } = setup(view());
    await user.hover(screen.getByRole('region'));
    await user.unhover(screen.getByRole('region'));
    expect(onHold.mock.calls).toEqual([[true], [false]]);
  });

  describe('hold lease', () => {
    afterEach(() => vi.useRealTimers());

    it('renews the hold while the pointer moves, but not on every move', () => {
      vi.useFakeTimers();
      vi.setSystemTime(0);
      const { onHold } = setup(view());
      const region = screen.getByRole('region');
      fireEvent.pointerEnter(region);
      fireEvent.pointerMove(region);
      fireEvent.pointerMove(region);
      expect(onHold.mock.calls).toEqual([[true]]);
      vi.setSystemTime(2500);
      fireEvent.pointerMove(region);
      expect(onHold.mock.calls).toEqual([[true], [true]]);
    });

    it('releases once when the pointer leaves, and not again without a new hold', () => {
      const { onHold } = setup(view());
      const region = screen.getByRole('region');
      fireEvent.pointerEnter(region);
      fireEvent.pointerLeave(region);
      act(() => {
        window.dispatchEvent(new Event('blur'));
      });
      expect(onHold.mock.calls).toEqual([[true], [false]]);
    });

    it('releases when a missing pointerleave is replaced by the page losing the pointer', () => {
      for (const lost of [
        () => document.dispatchEvent(new Event('mouseleave')),
        () => window.dispatchEvent(new Event('blur')),
        () => fireEvent.pointerCancel(screen.getByRole('region')),
      ]) {
        const { onHold, unmount } = setup(view());
        fireEvent.pointerEnter(screen.getByRole('region'));
        act(() => {
          lost();
        });
        expect(onHold.mock.calls).toEqual([[true], [false]]);
        unmount();
      }
    });

    it('releases when the page becomes hidden', () => {
      const { onHold } = setup(view());
      fireEvent.pointerEnter(screen.getByRole('region'));
      const state = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
      act(() => {
        document.dispatchEvent(new Event('visibilitychange'));
      });
      state.mockRestore();
      expect(onHold.mock.calls).toEqual([[true], [false]]);
    });

    it('sends nothing when it was never held', () => {
      const { onHold } = setup(view());
      act(() => {
        window.dispatchEvent(new Event('blur'));
        document.dispatchEvent(new Event('mouseleave'));
      });
      expect(onHold).not.toHaveBeenCalled();
    });
  });

  it('exposes priority and kind for a future mascot and renders its slot', () => {
    const { container } = render(
      <Popup
        view={view({ priority: 'p2', kind: 'readyToReview' })}
        onOpen={vi.fn()}
        onGo={vi.fn()}
        onClose={vi.fn()}
        onHold={vi.fn()}
        mascot={<span data-testid="vie" />}
      />,
    );
    const root = container.querySelector('.pop');
    expect(root).toHaveAttribute('data-priority', 'p2');
    expect(root).toHaveAttribute('data-kind', 'readyToReview');
    expect(screen.getByTestId('vie')).toBeInTheDocument();
  });

  it('has no accessibility violations in either language', async () => {
    const { container, unmount } = setup(view({ more: 2 }));
    await expectNoAxeViolations(container);
    unmount();
    setLanguagePreference('en');
    const second = setup(view({ kind: 'readyToReview', priority: 'p2' }));
    await expectNoAxeViolations(second.container);
  });
});
