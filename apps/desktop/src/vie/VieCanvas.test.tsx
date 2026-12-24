import { act, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const create = vi.hoisted(() => vi.fn());
vi.mock('./VieRenderer', () => ({ VieRenderer: { create } }));

import { RELEASE_AFTER_HIDDEN_MS, VieCanvas } from './VieCanvas';

function fakeRenderer() {
  return {
    showPose: vi.fn(),
    play: vi.fn(),
    setGaze: vi.fn(),
    setActive: vi.fn(),
    releaseGpu: vi.fn(),
    restoreGpu: vi.fn(),
    dispose: vi.fn(),
  };
}

function setHidden(hidden: boolean) {
  Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden });
  document.dispatchEvent(new Event('visibilitychange'));
}

beforeEach(() => {
  create.mockReset();
  setHidden(false);
});

describe('VieCanvas', () => {
  it('shows the static image with an accessible name while the model loads', () => {
    create.mockReturnValue(new Promise(() => {}));
    const { container } = render(<VieCanvas size={120} label="Vie" />);
    const wrapper = screen.getByRole('img', { name: 'Vie' });
    expect(wrapper).toHaveAttribute('data-vie-phase', 'loading');
    expect(container.querySelector('img')).not.toBeNull();
  });

  it('falls back to the static image when WebGL or the model fails', async () => {
    create.mockRejectedValue(new Error('no webgl'));
    const { container } = render(<VieCanvas size={120} label="Vie" />);
    await waitFor(() =>
      expect(screen.getByRole('img', { name: 'Vie' })).toHaveAttribute('data-vie-phase', 'failed'),
    );
    expect(container.querySelector('img')).not.toBeNull();
  });

  it('never creates a renderer when 3D is off', () => {
    const { container } = render(<VieCanvas size={120} label="Vie" enabled={false} />);
    expect(create).not.toHaveBeenCalled();
    expect(screen.getByRole('img', { name: 'Vie' })).toHaveAttribute('data-vie-phase', 'off');
    expect(container.querySelector('img')).not.toBeNull();
  });

  it('hides the image once the renderer is ready and shows the requested pose', async () => {
    const vie = fakeRenderer();
    create.mockResolvedValue(vie);
    const { container } = render(<VieCanvas size={120} label="Vie" pose="EXP_Happy" />);
    await waitFor(() =>
      expect(screen.getByRole('img', { name: 'Vie' })).toHaveAttribute('data-vie-phase', 'ready'),
    );
    expect(container.querySelector('img')).toBeNull();
    // The pose follows in an effect, which React may run a moment after "ready" is in the page.
    await waitFor(() => expect(vie.showPose).toHaveBeenCalledWith('EXP_Happy'));
    expect(vie.play).not.toHaveBeenCalled();
  });

  it('keeps a still pose under reduced motion (the test environment sets it) and drops gaze', async () => {
    const vie = fakeRenderer();
    create.mockResolvedValue(vie);
    render(<VieCanvas size={120} label="Vie" animation="MOTION_Wave" loop gaze={{ x: 1, y: 0 }} />);
    await waitFor(() =>
      expect(screen.getByRole('img', { name: 'Vie' })).toHaveAttribute('data-vie-phase', 'ready'),
    );
    await waitFor(() => expect(vie.showPose).toHaveBeenCalledWith('REST'));
    expect(vie.play).not.toHaveBeenCalled();
    expect(vie.setGaze).toHaveBeenLastCalledWith(null);
  });

  it('disposes the renderer on unmount and when it was created after unmount', async () => {
    const vie = fakeRenderer();
    create.mockResolvedValue(vie);
    const { unmount } = render(<VieCanvas size={120} label="Vie" />);
    await waitFor(() =>
      expect(screen.getByRole('img', { name: 'Vie' })).toHaveAttribute('data-vie-phase', 'ready'),
    );
    unmount();
    expect(vie.dispose).toHaveBeenCalledTimes(1);

    const late = fakeRenderer();
    let resolve!: (value: unknown) => void;
    create.mockReturnValue(new Promise((r) => (resolve = r)));
    const second = render(<VieCanvas size={120} label="Vie" />);
    second.unmount();
    await act(async () => resolve(late));
    expect(late.dispose).toHaveBeenCalledTimes(1);
  });

  it('pauses when hidden, frees the GPU after a delay and restores it when shown', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const vie = fakeRenderer();
      create.mockResolvedValue(vie);
      render(<VieCanvas size={120} label="Vie" />);
      await vi.waitFor(() =>
        expect(screen.getByRole('img', { name: 'Vie' })).toHaveAttribute('data-vie-phase', 'ready'),
      );

      act(() => setHidden(true));
      expect(vie.setActive).toHaveBeenLastCalledWith(false);
      expect(vie.releaseGpu).not.toHaveBeenCalled();
      act(() => {
        vi.advanceTimersByTime(RELEASE_AFTER_HIDDEN_MS + 10);
      });
      expect(vie.releaseGpu).toHaveBeenCalledTimes(1);

      act(() => setHidden(false));
      expect(vie.restoreGpu).toHaveBeenCalledTimes(1);
      expect(vie.setActive).toHaveBeenLastCalledWith(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it('does not release the GPU if the window comes back before the delay', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const vie = fakeRenderer();
      create.mockResolvedValue(vie);
      render(<VieCanvas size={120} label="Vie" />);
      await vi.waitFor(() =>
        expect(screen.getByRole('img', { name: 'Vie' })).toHaveAttribute('data-vie-phase', 'ready'),
      );
      act(() => setHidden(true));
      act(() => {
        vi.advanceTimersByTime(RELEASE_AFTER_HIDDEN_MS - 1000);
      });
      act(() => setHidden(false));
      act(() => {
        vi.advanceTimersByTime(RELEASE_AFTER_HIDDEN_MS);
      });
      expect(vie.releaseGpu).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });
});
