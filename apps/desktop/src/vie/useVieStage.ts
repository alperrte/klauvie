import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type DOMAttributes,
  type RefObject,
} from 'react';

import modelUrl from '../assets/vie/CH_Vie_anim.glb?url';
import { useReducedMotion } from '../lib/useReducedMotion';
import { DeskDirector, type DeskInputs } from './deskDirector';
import { motionRules, type Mood } from './director';
import { useVieSettings } from './settings';
import { VieRenderer } from './VieRenderer';
import { playingLine } from './voice';

/** A hidden window frees its GPU context after this long and gets it back when it shows again. */
const RELEASE_AFTER_HIDDEN_MS = 30_000;

export type VieStagePhase = 'loading' | 'ready' | 'failed' | 'off';

type PointerHandlers = Pick<
  DOMAttributes<HTMLDivElement>,
  'onPointerDown' | 'onPointerMove' | 'onPointerUp' | 'onPointerCancel' | 'onLostPointerCapture'
>;

export interface VieStageOptions {
  mood: Mood;
  /** False keeps Vie from starting an Easter egg by itself, whatever the user's setting says. */
  eggs?: boolean;
}

export interface VieStageHandle {
  phase: VieStagePhase;
  /** False with 3D off or without WebGL: only the still image is drawn and no stage is needed. */
  use3d: boolean;
  /** Vie keeps still: the user's setting or the system asks for it. */
  reduced: boolean;
  /** Vie's director while the model is ready, otherwise null. */
  director: RefObject<DeskDirector | null>;
  stage: RefObject<HTMLDivElement | null>;
  anchor: RefObject<HTMLDivElement | null>;
  /** Clicks, drags and pets on the square Vie stands in. */
  handlers: PointerHandlers;
}

function webglAvailable(): boolean {
  return typeof window !== 'undefined' && typeof window.WebGLRenderingContext !== 'undefined';
}

/**
 * Vie's 3D runtime for one screen: the renderer, its director, the pointer and the GPU's life
 * cycle. Exactly one screen that uses it may be mounted at a time, so the app keeps a single WebGL
 * context. `VieStage` draws what it returns.
 */
export function useVieStage({ mood, eggs = true }: VieStageOptions): VieStageHandle {
  const settings = useVieSettings();
  const systemReduced = useReducedMotion();
  const stage = useRef<HTMLDivElement>(null);
  const anchor = useRef<HTMLDivElement>(null);
  const director = useRef<DeskDirector | null>(null);
  const use3d = settings.threeD && webglAvailable();
  const [phase, setPhase] = useState<VieStagePhase>(use3d ? 'loading' : 'off');

  const allowed = motionRules(settings, systemReduced);
  const rules = { ...allowed, eggs: allowed.eggs && eggs };
  const inputs: DeskInputs = useMemo(
    () => ({ mood, rules, activity: settings.activity }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [mood, rules.reduced, rules.idles, rules.eggs, rules.cursor, rules.approach, settings.activity],
  );
  const latest = useRef(inputs);
  useLayoutEffect(() => {
    latest.current = inputs;
  }, [inputs]);

  // Renderer and director: created with 3D on, everything released in the cleanup.
  useEffect(() => {
    const container = stage.current;
    const hit = anchor.current;
    if (!use3d || !container || !hit) {
      setPhase('off');
      return undefined;
    }
    let cancelled = false;
    let renderer: VieRenderer | null = null;
    let releaseTimer: number | undefined;
    setPhase('loading');

    // The voice does not wait for a stage: a Vie that appears in mid-sentence speaks along.
    const joinLine = () => {
      const line = playingLine();
      if (line) director.current?.speak(line);
    };
    const onVisibility = () => {
      if (!renderer) return;
      window.clearTimeout(releaseTimer);
      if (document.hidden) {
        director.current?.setVisible(false);
        releaseTimer = window.setTimeout(() => renderer?.releaseGpu(), RELEASE_AFTER_HIDDEN_MS);
      } else {
        renderer.restoreGpu();
        director.current?.setVisible(true);
        joinLine();
      }
    };
    const observer = new ResizeObserver(() => director.current?.layout());

    VieRenderer.create({
      container,
      modelUrl,
      compileFirst: true,
      // The graphics driver can take the context away: the still image stands in until it is back.
      onContextLost: () => setPhase('failed'),
      onContextRestored: () => setPhase('ready'),
    })
      .then((created) => {
        if (cancelled) {
          created.dispose();
          return;
        }
        renderer = created;
        director.current = new DeskDirector(
          created,
          { stage: container, anchor: hit },
          latest.current,
        );
        observer.observe(container);
        observer.observe(hit);
        document.addEventListener('visibilitychange', onVisibility);
        if (document.hidden) onVisibility();
        else joinLine();
        setPhase('ready');
      })
      .catch(() => {
        if (!cancelled) setPhase('failed');
      });

    return () => {
      cancelled = true;
      window.clearTimeout(releaseTimer);
      observer.disconnect();
      document.removeEventListener('visibilitychange', onVisibility);
      director.current?.dispose();
      director.current = null;
      renderer?.dispose();
      renderer = null;
    };
  }, [use3d]);

  useEffect(() => {
    director.current?.setInputs(inputs);
  }, [inputs]);

  // The layout around Vie follows the data; keep Vie standing in its anchor after every render.
  useLayoutEffect(() => {
    director.current?.layout();
  });

  // The pointer inside this window only (Vie follows it in stages). Nothing outside the app is
  // observed, and the position is never stored or sent.
  useEffect(() => {
    if (phase !== 'ready' || !rules.cursor) {
      director.current?.trackPointer(null);
      return undefined;
    }
    const onMove = (event: PointerEvent) =>
      director.current?.trackPointer({ x: event.clientX, y: event.clientY });
    const onLeave = () => director.current?.trackPointer(null);
    window.addEventListener('pointermove', onMove, { passive: true });
    document.documentElement.addEventListener('pointerleave', onLeave);
    window.addEventListener('blur', onLeave);
    return () => {
      window.removeEventListener('pointermove', onMove);
      document.documentElement.removeEventListener('pointerleave', onLeave);
      window.removeEventListener('blur', onLeave);
    };
  }, [phase, rules.cursor]);

  return {
    phase,
    use3d,
    reduced: rules.reduced,
    director,
    stage,
    anchor,
    handlers: {
      onPointerDown: (event) => director.current?.pointerDown(event.nativeEvent),
      onPointerMove: (event) => director.current?.pointerMove(event.nativeEvent),
      onPointerUp: (event) => director.current?.pointerUp(event.nativeEvent),
      onPointerCancel: () => director.current?.pointerCancel(),
      onLostPointerCapture: () => director.current?.pointerCancel(),
    },
  };
}
