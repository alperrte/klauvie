import { render } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { NOW, notification, session } from '../test/factories';

const reserveSpeech = vi.hoisted(() => vi.fn());
const markVoiced = vi.hoisted(() => vi.fn());
vi.mock('./voice', () => ({ reserveSpeech, markVoiced, previewSpeech: vi.fn() }));
const create = vi.hoisted(() => vi.fn());
vi.mock('./VieRenderer', () => ({ VieRenderer: { create } }));

import { DeskVie } from './DeskVie';

beforeEach(() => {
  reserveSpeech.mockReset();
  markVoiced.mockReset();
  create.mockReset();
});

describe('DeskVie without WebGL', () => {
  it('shows the still picture, hidden from assistive technology, and loads no model', () => {
    const { container } = render(<DeskVie notifications={[]} sessions={[session()]} now={NOW} />);
    const vie = container.querySelector('.desk-vie');
    expect(vie).toHaveAttribute('data-vie-phase', 'off');
    expect(vie).toHaveAttribute('aria-hidden', 'true');
    expect(vie?.querySelector('img')).toHaveAttribute('alt', '');
    expect(container.querySelector('.desk-stage')).toBeNull();
    expect(create).not.toHaveBeenCalled();
  });

  it('never voices the notifications that were already there', () => {
    const old = notification({ createdAt: Date.now() });
    const { rerender } = render(<DeskVie notifications={[old]} sessions={[]} now={NOW} />);
    rerender(<DeskVie notifications={[old]} sessions={[]} now={NOW} />);
    expect(reserveSpeech).not.toHaveBeenCalled();
  });

  it('voices a fresh arrival once, P1 first, and marks the rest of the batch as voiced', () => {
    const start = vi.fn();
    reserveSpeech.mockReturnValue({ start });
    const { rerender } = render(<DeskVie notifications={[]} sessions={[]} now={NOW} />);
    const now = Date.now();
    const review = notification({
      kind: { kind: 'readyToReview' },
      priority: 'p2',
      createdAt: now,
    });
    const ask = notification({
      kind: { kind: 'needsAttention', attention: 'question' },
      priority: 'p1',
      provider: 'codex',
      createdAt: now - 1000,
    });
    const batch = [review, ask];
    rerender(<DeskVie notifications={batch} sessions={[]} now={NOW} />);
    expect(reserveSpeech).toHaveBeenCalledTimes(1);
    expect(reserveSpeech).toHaveBeenCalledWith(
      expect.objectContaining({ receipt: ask.receipt, kind: 'question', provider: 'codex' }),
    );
    expect(start).toHaveBeenCalledTimes(1);
    expect(markVoiced).toHaveBeenCalledWith(review.receipt);
    expect(markVoiced).toHaveBeenCalledWith(ask.receipt);

    rerender(<DeskVie notifications={[...batch]} sessions={[]} now={NOW} />);
    expect(reserveSpeech).toHaveBeenCalledTimes(1);
  });

  it('stays silent for an arrival that is already old news or already read', () => {
    const { rerender } = render(<DeskVie notifications={[]} sessions={[]} now={NOW} />);
    const stale = notification({ createdAt: Date.now() - 60_000 });
    const read = notification({ createdAt: Date.now(), readAt: Date.now() });
    rerender(<DeskVie notifications={[stale, read]} sessions={[]} now={NOW} />);
    expect(reserveSpeech).not.toHaveBeenCalled();
  });
});
