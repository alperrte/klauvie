import { act, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { NOW, session } from '../test/factories';

const attach = vi.hoisted(() => vi.fn());
vi.mock('./announcer', () => ({ announcer: { attach } }));
const create = vi.hoisted(() => vi.fn());
vi.mock('./VieRenderer', () => ({ VieRenderer: { create } }));
const notice = vi.hoisted(() => vi.fn());
const limitNotice = vi.hoisted(() => vi.fn());
vi.mock('./deskDirector', () => ({
  DeskDirector: class {
    notice = notice;
    limitNotice = limitNotice;
    update = vi.fn();
    layout = vi.fn();
    trackPointer = vi.fn();
    dispose = vi.fn();
  },
}));

import { DeskVie } from './DeskVie';

beforeEach(() => {
  attach.mockReset();
  attach.mockReturnValue(() => undefined);
  notice.mockReset();
  limitNotice.mockReset();
  create.mockReset();
});

describe('DeskVie without WebGL', () => {
  it('shows the still picture, hidden from assistive technology, and loads no model', () => {
    const { container } = render(<DeskVie sessions={[session()]} now={NOW} />);
    const vie = container.querySelector('.desk-vie');
    expect(vie).toHaveAttribute('data-vie-phase', 'off');
    expect(vie).toHaveAttribute('aria-hidden', 'true');
    expect(vie?.querySelector('img')).toHaveAttribute('alt', '');
    expect(container.querySelector('.desk-stage')).toBeNull();
    expect(create).not.toHaveBeenCalled();
  });
});

const QUESTION = { id: '1', kind: 'question', limit: null };

describe('DeskVie and the voice queue', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('leaves the notice to the voice alone while there is no 3D Vie', () => {
    const detach = vi.fn();
    attach.mockReturnValue(detach);
    const { unmount } = render(<DeskVie sessions={[]} now={NOW} />);
    expect(attach.mock.calls[0]![0](QUESTION, vi.fn())).toBe(false);
    unmount();
    expect(detach).toHaveBeenCalledTimes(1);
  });

  it('acts notices out; a silent limit never cuts a session, a hidden window shows nothing', async () => {
    vi.stubGlobal('WebGLRenderingContext', class {});
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    create.mockResolvedValue({ dispose: vi.fn() });
    render(<DeskVie sessions={[]} now={NOW} />);
    await act(async () => {});
    const perform = attach.mock.calls[0]![0];
    const start = vi.fn();
    expect(perform(QUESTION, start)).toBe(true);
    expect(notice).toHaveBeenCalledWith('question', start);
    expect(perform({ kind: 'limitReached', limit: { kind: 'limitReached' } }, null)).toBe(true);
    expect(limitNotice).toHaveBeenCalledWith('limitReached');

    const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true);
    expect(perform(QUESTION, start)).toBe(false);
    hidden.mockRestore();
    expect(notice).toHaveBeenCalledTimes(1);
  });
});

describe('DeskVie with WebGL', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('shows the still picture while the graphics context is lost, then 3D again', async () => {
    vi.stubGlobal('WebGLRenderingContext', class {});
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    create.mockResolvedValue({ dispose: vi.fn() });
    const { container } = render(<DeskVie sessions={[]} now={NOW} />);
    await act(async () => {});
    const vie = container.querySelector('.desk-vie');
    expect(vie).toHaveAttribute('data-vie-phase', 'ready');
    expect(vie?.querySelector('img')).toBeNull();

    const options = create.mock.calls[0]![0];
    act(() => options.onContextLost());
    expect(vie?.querySelector('img')).not.toBeNull();
    act(() => options.onContextRestored());
    expect(vie).toHaveAttribute('data-vie-phase', 'ready');
    expect(vie?.querySelector('img')).toBeNull();
    expect(create).toHaveBeenCalledTimes(1);
  });
});
