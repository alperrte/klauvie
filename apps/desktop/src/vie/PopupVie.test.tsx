import { act, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import type { PopupView } from '../api/types';

const reserveSpeech = vi.hoisted(() => vi.fn());
const speakerFreeAt = vi.hoisted(() => vi.fn((now: number) => now));
vi.mock('./voice', () => ({ reserveSpeech, speakerFreeAt }));
const create = vi.hoisted(() => vi.fn());
vi.mock('./VieRenderer', () => ({ VieRenderer: { create } }));

import { PopupVie } from './PopupVie';
import { setVieSettings } from './settings';

function view(overrides: Partial<PopupView> = {}): PopupView {
  return {
    id: '7',
    limit: null,
    priority: 'p1',
    kind: 'question',
    provider: 'claude',
    project: 'klauvie',
    more: 0,
    ...overrides,
  };
}

function speech() {
  return { durationMs: 1000, level: () => 0, stop: vi.fn(), done: new Promise<void>(() => {}) };
}

beforeEach(() => {
  reserveSpeech.mockReset();
  create.mockReset();
});

describe('PopupVie without WebGL', () => {
  it('tells the window once that Vie has arrived, so its empty area lets clicks through', () => {
    const onSettled = vi.fn();
    const { rerender } = render(
      <PopupVie view={view()} closing={false} onSettled={onSettled}>
        <p>panel</p>
      </PopupVie>,
    );
    expect(onSettled.mock.calls).toEqual([[true]]);
    rerender(
      <PopupVie view={view({ id: '9' })} closing={false} onSettled={onSettled}>
        <p>panel</p>
      </PopupVie>,
    );
    expect(onSettled.mock.calls).toEqual([[true]]);
  });

  it('shows the still picture and the panel at once, and never loads the model', () => {
    const { container } = render(
      <PopupVie view={view()} closing={false}>
        <button type="button">panel</button>
      </PopupVie>,
    );
    const stage = container.querySelector('.pop-stage');
    expect(stage).toHaveAttribute('data-vie-phase', 'off');
    expect(stage).not.toHaveAttribute('data-await');
    expect(stage).not.toHaveAttribute('data-pull');
    expect(container.querySelector('img.pop-vie-still')).toHaveAttribute('aria-hidden', 'true');
    expect(screen.getByRole('button', { name: 'panel' })).toBeVisible();
    expect(create).not.toHaveBeenCalled();
  });

  it('reserves the voice once per notification and starts it right away', () => {
    const line = speech();
    const start = vi.fn(() => line);
    reserveSpeech.mockReturnValue({ start });
    const { rerender } = render(
      <PopupVie view={view()} closing={false}>
        <span>panel</span>
      </PopupVie>,
    );
    expect(reserveSpeech).toHaveBeenCalledTimes(1);
    expect(reserveSpeech).toHaveBeenCalledWith({
      notice: view(),
      locale: 'tr',
      enabled: true,
    });
    expect(start).toHaveBeenCalledTimes(1);

    // The same notification updated (more count) is not voiced again.
    rerender(
      <PopupVie view={view({ more: 2 })} closing={false}>
        <span>panel</span>
      </PopupVie>,
    );
    expect(reserveSpeech).toHaveBeenCalledTimes(1);

    // A new notification replaces the line: the old one stops.
    rerender(
      <PopupVie view={view({ id: '8', kind: 'readyToReview', provider: 'codex' })} closing={false}>
        <span>panel</span>
      </PopupVie>,
    );
    expect(line.stop).toHaveBeenCalled();
    expect(reserveSpeech).toHaveBeenCalledTimes(2);
    expect(reserveSpeech).toHaveBeenLastCalledWith(
      expect.objectContaining({
        notice: view({ id: '8', kind: 'readyToReview', provider: 'codex' }),
      }),
    );
  });

  it('waits for the main window to finish its line instead of losing its own', () => {
    vi.useFakeTimers();
    speakerFreeAt.mockImplementationOnce((now) => now + 1_000);
    const start = vi.fn(speech);
    reserveSpeech.mockReturnValue({ start });
    render(
      <PopupVie view={view({ id: '11' })} closing={false}>
        <span>panel</span>
      </PopupVie>,
    );
    expect(start).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1_000);
    expect(start).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });

  it('passes the voice setting through and stops speaking when the popup closes', () => {
    act(() => setVieSettings({ voice: false }));
    reserveSpeech.mockReturnValue(null);
    const { rerender, container } = render(
      <PopupVie view={view()} closing={false}>
        <span>panel</span>
      </PopupVie>,
    );
    expect(reserveSpeech).toHaveBeenCalledWith(expect.objectContaining({ enabled: false }));

    act(() => setVieSettings({ voice: true }));
    const line = speech();
    reserveSpeech.mockReturnValue({ start: () => line });
    rerender(
      <PopupVie view={view({ id: '9' })} closing={false}>
        <span>panel</span>
      </PopupVie>,
    );
    rerender(
      <PopupVie view={view({ id: '9' })} closing>
        <span>panel</span>
      </PopupVie>,
    );
    expect(line.stop).toHaveBeenCalled();
    expect(container.querySelector('.pop-stage')).toHaveAttribute('data-closing', 'true');
  });
});

it('says when a line begins and when it is over, also for a line that is replaced', async () => {
  const onSpeaking = vi.fn();
  let finish: () => void = () => undefined;
  const lines = [speech(), { ...speech(), done: new Promise<void>((done) => (finish = done)) }];
  reserveSpeech.mockImplementation(() => {
    const line = lines.shift()!;
    return { start: () => line };
  });
  const popup = (id: string) => (
    <PopupVie view={view({ id })} closing={false} onSpeaking={onSpeaking}>
      <span>panel</span>
    </PopupVie>
  );
  const [first, second] = lines as [ReturnType<typeof speech>, ReturnType<typeof speech>];
  const { rerender } = render(popup('21'));
  rerender(popup('22'));
  // The replaced line ends before the next one begins, and does not take it along.
  expect(first.stop).toHaveBeenCalled();
  expect(second.stop).not.toHaveBeenCalled();
  expect(onSpeaking.mock.calls).toEqual([[true], [false], [true]]);
  await act(async () => finish());
  expect(onSpeaking).toHaveBeenLastCalledWith(false);
});

describe('PopupVie with WebGL', () => {
  beforeEach(() => vi.stubGlobal('WebGLRenderingContext', class {}));
  afterEach(() => vi.unstubAllGlobals());

  it('compiles the shaders beside the page, so the panel is not held back', () => {
    create.mockReturnValue(new Promise(() => {}));
    vi.stubGlobal(
      'ResizeObserver',
      class {
        disconnect() {}
      },
    );
    render(
      <PopupVie view={view({ kind: 'permission' })} closing={false}>
        <button type="button">panel</button>
      </PopupVie>,
    );
    expect(create).toHaveBeenCalledWith(expect.objectContaining({ compileFirst: true }));
    expect(screen.getByRole('button', { name: 'panel' })).toBeVisible();
  });

  it('shows the still picture and the whole panel when the context is lost on the way in', async () => {
    const motion = { matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() };
    vi.stubGlobal('matchMedia', () => motion);
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe = vi.fn();
        disconnect = vi.fn();
      },
    );
    const renderer = {
      addObject: vi.fn(),
      removeObject: vi.fn(),
      setOrtho: vi.fn(),
      setTimeScale: vi.fn(),
      setMouthSource: vi.fn(),
      addStepHook: () => () => undefined,
      play: vi.fn(),
      showPose: vi.fn(),
      dispose: vi.fn(),
    };
    create.mockResolvedValue(renderer);
    const { container } = render(
      <PopupVie view={view({ kind: 'question' })} closing={false}>
        <button type="button">panel</button>
      </PopupVie>,
    );
    await act(async () => {});
    const stage = container.querySelector('.pop-stage');
    const panel = container.querySelector<HTMLElement>('.pop-panel')!;
    expect(stage).toHaveAttribute('data-vie-phase', 'ready');
    expect(panel.style.transform).not.toBe('');

    const options = create.mock.calls[0]![0];
    act(() => options.onContextLost());
    expect(container.querySelector('img.pop-vie-still')).not.toBeNull();
    expect(panel.style.transform).toBe('');

    act(() => options.onContextRestored());
    expect(container.querySelector('img.pop-vie-still')).toBeNull();
    expect(renderer.showPose).toHaveBeenCalledTimes(1);
    expect(create).toHaveBeenCalledTimes(1);
  });
});
