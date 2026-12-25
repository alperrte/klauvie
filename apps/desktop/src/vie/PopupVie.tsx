/*
 * Vie in the desktop popup (KL-014G). The popup window is a transparent stage: the panel sits in its
 * bottom-right corner and Vie stands in the strip to its left. Per notification:
 *
 * - question / otherAttention: A02. Vie flies in from the right and pulls the panel in; the panel's
 *   travel follows Vie's clip time frame by frame (manifest `panel.offsetPx`).
 * - permission: A04 thinking; review: R01 (a calm "have a look", never A03: Stop is not success).
 * - plan limits: A02 when one runs low, A05 when nothing is left, R01 when it starts again.
 *
 * The voice line starts at the clip's voice cue; a hold loops while it plays, then freezes
 * (0 FPS). `onSpeaking` lets the window stay until the sentence is over. Hovering the panel
 * fast-forwards the entrance, and the panel's buttons work at every moment. Reduced motion shows a
 * still pose; with 3D off (or no WebGL) a still picture stands in and the voice still plays.
 *
 * KL-014G.1: `onSettled` tells the window whether Vie is still flying in (`false`, only A02's
 * entrance crosses the strip above the panel) or has arrived (`true`). Once she has, the native
 * window keeps only the panel and her corner, and the rest of its transparent area lets clicks
 * through to the desktop.
 */
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { BoxGeometry, Mesh, MeshBasicMaterial } from 'three';

import type { PopupId, PopupView } from '../api/types';
import fallbackSrc from '../assets/vie/vie-fallback.webp';
import modelUrl from '../assets/vie/CH_Vie_anim.glb?url';
import { useI18n } from '../i18n';
import { useReducedMotion } from '../lib/useReducedMotion';
import { clipSeconds, HOLD_LOOP_MS, motionRules, noticeEntry, voiceCue } from './director';
import { PANEL_START_PX, panelBox, panelOffsetPx, popupOrtho, pullsPanel } from './popupPlan';
import { useVieSettings } from './settings';
import { reserveSpeech, speakerFreeAt, type Speech } from './voice';
import { VieRenderer } from './VieRenderer';

type Phase = 'loading' | 'ready' | 'failed' | 'off';

/** The panel never waits longer than this for Vie's model; after it, it shows on its own. */
export const PANEL_WAIT_MS = 600;
/** Hovering the panel plays the rest of the entrance this much faster. */
export const HURRY = 3;

function webglAvailable(): boolean {
  return typeof window !== 'undefined' && typeof window.WebGLRenderingContext !== 'undefined';
}

interface PopupVieProps {
  view: PopupView;
  /** The backend is about to close the window: Vie leaves, the panel fades. */
  closing: boolean;
  /** The popup panel itself. */
  children: ReactNode;
  /** Vie has arrived (`true`) or is flying in (`false`); called on changes only. */
  onSettled?: (settled: boolean) => void;
  /** Vie's line begins (`true`) or is over (`false`). */
  onSpeaking?: (speaking: boolean) => void;
}

export function PopupVie({ view, closing, children, onSettled, onSpeaking }: PopupVieProps) {
  const settings = useVieSettings();
  const systemReduced = useReducedMotion();
  const { locale } = useI18n();
  const reduced = motionRules(settings, systemReduced).reduced;
  const use3d = settings.threeD && webglAvailable();
  const [phase, setPhase] = useState<Phase>(use3d ? 'loading' : 'off');
  const [waited, setWaited] = useState(false);

  const stage = useRef<HTMLDivElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const vie = useRef<VieRenderer | null>(null);
  const occluder = useRef<Mesh | null>(null);
  const speech = useRef<Speech | null>(null);
  const reservation = useRef<{ id: PopupId; start: (() => Speech | null) | null } | null>(null);
  const entered = useRef<{ id: PopupId; flat: boolean } | null>(null);
  const hurry = useRef<() => void>(() => undefined);
  const settledSent = useRef<boolean | null>(null);
  const onSettledRef = useRef(onSettled);
  const onSpeakingRef = useRef(onSpeaking);
  useLayoutEffect(() => {
    onSettledRef.current = onSettled;
    onSpeakingRef.current = onSpeaking;
  }, [onSettled, onSpeaking]);
  const latest = useRef({ view, voice: settings.voice, reduced, locale, closing });
  useLayoutEffect(() => {
    latest.current = { view, voice: settings.voice, reduced, locale, closing };
  }, [view, settings.voice, reduced, locale, closing]);

  // Renderer: created with 3D on, everything released in the cleanup (the window is destroyed
  // when no popup is left, so this lives only while a popup shows).
  useEffect(() => {
    const container = stage.current;
    if (!use3d || !container) {
      setPhase('off');
      return undefined;
    }
    let cancelled = false;
    let renderer: VieRenderer | null = null;
    const box = new BoxGeometry(1, 1, 1);
    // Depth only: hides the parts of Vie that are behind the panel, draws nothing itself.
    const material = new MeshBasicMaterial({ colorWrite: false });
    const mesh = new Mesh(box, material);
    mesh.renderOrder = -1;
    const frame = () => {
      const r = renderer;
      if (!r) return;
      r.setOrtho(popupOrtho(container.clientWidth, container.clientHeight));
    };
    const observer = new ResizeObserver(frame);
    setPhase('loading');

    VieRenderer.create({
      container,
      modelUrl,
      compileFirst: true,
      // As on the desk: without its graphics context the popup shows the still picture at once.
      onContextLost: () => setPhase('failed'),
      onContextRestored: () => setPhase('ready'),
    })
      .then((created) => {
        if (cancelled) {
          created.dispose();
          return;
        }
        renderer = created;
        vie.current = created;
        occluder.current = mesh;
        created.addObject(mesh);
        frame();
        observer.observe(container);
        setPhase('ready');
      })
      .catch(() => {
        if (!cancelled) setPhase('failed');
      });

    return () => {
      cancelled = true;
      observer.disconnect();
      renderer?.removeObject(mesh);
      box.dispose();
      material.dispose();
      renderer?.dispose();
      renderer = null;
      vie.current = null;
      occluder.current = null;
    };
  }, [use3d]);

  // The panel waits a moment for the model, never longer.
  useEffect(() => {
    if (phase !== 'loading' || waited) return undefined;
    const timer = window.setTimeout(() => setWaited(true), PANEL_WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [phase, waited]);

  // A new notification's voice is stopped only when the next one replaces it or the window ends.
  // Layout effect: it ends before the next entrance below may start its own line.
  const { id, kind } = view;
  useLayoutEffect(
    () => () => {
      if (!speech.current) return;
      speech.current.stop();
      speech.current = null;
      onSpeakingRef.current?.(false);
      vie.current?.setMouthSource(null);
    },
    [id],
  );

  const settled = phase !== 'loading' || waited;
  const ready = phase === 'ready';

  // The entrance. Layout effect: the panel's start position is set before the first paint.
  useLayoutEffect(() => {
    if (!settled) return undefined;
    const renderer = ready ? vie.current : null;
    const panelEl = panel.current;
    const entry = noticeEntry(kind);
    const { view: notice, voice, locale: lang } = latest.current;
    if (reservation.current?.id !== id) {
      const reserved = reserveSpeech({ notice, locale: lang, enabled: voice });
      reservation.current = { id, start: reserved?.start ?? null };
    }
    const timers: number[] = [];
    const settle = (arrived: boolean) => {
      if (settledSent.current === arrived) return;
      settledSent.current = arrived;
      onSettledRef.current?.(arrived);
    };
    let removeHook: (() => void) | null = null;
    let holdDone = false;
    let speaking = false;
    let waiting = false;

    const freeze = () => {
      if (holdDone && !speaking && !waiting && renderer && entry.hold && !latest.current.closing) {
        renderer.stop();
      }
    };
    const say = () => {
      const res = reservation.current;
      if (!res || res.id !== id || !res.start || waiting || latest.current.closing) return;
      const now = Date.now();
      const freeAt = speakerFreeAt(now);
      if (freeAt > now) {
        // The main window is still finishing its line: this one follows it.
        waiting = true;
        timers.push(
          window.setTimeout(() => {
            waiting = false;
            say();
          }, freeAt - now),
        );
        return;
      }
      const start = res.start;
      res.start = null;
      const line = start();
      if (!line) return;
      speech.current = line;
      speaking = true;
      onSpeakingRef.current?.(true);
      renderer?.setMouthSource(() => line.level());
      void line.done.then(() => {
        speaking = false;
        // Stopped: another line, or none, has taken over.
        if (speech.current !== line) return;
        speech.current = null;
        onSpeakingRef.current?.(false);
        renderer?.setMouthSource(null);
        freeze();
      });
    };
    const placeOccluder = (offset: number) => {
      const mesh = occluder.current;
      if (!mesh || !panelEl) return;
      const b = panelBox(offset, panelEl.offsetWidth, panelEl.offsetHeight);
      mesh.position.set(b.x, b.y, b.z);
      mesh.scale.set(b.width, b.height, b.depth);
    };
    const setOffset = (offset: number) => {
      if (panelEl) panelEl.style.transform = offset ? `translateX(${offset}px)` : '';
      placeOccluder(offset);
    };

    const previous = entered.current;
    const late = previous?.id === id && previous.flat;
    entered.current = { id, flat: renderer === null };

    if (!renderer) {
      // No 3D (off, failed or still loading): the panel is there at once; the voice still plays.
      setOffset(0);
      settle(true);
      say();
      return () => timers.forEach((t) => window.clearTimeout(t));
    }

    renderer.setTimeScale(1);
    if (late || latest.current.reduced) {
      // A still pose. `late`: the model arrived after the panel was already shown; no replay.
      setOffset(0);
      settle(true);
      renderer.showPose(entry.hold ?? entry.enter, {
        at: entry.hold ? 0 : clipSeconds(entry.enter),
      });
      if (speech.current) {
        const line = speech.current;
        renderer.setMouthSource(() => line.level());
      }
      say();
      return () => timers.forEach((t) => window.clearTimeout(t));
    }

    const pull = pullsPanel(kind);
    const cue = voiceCue(entry.enter) ?? 0;
    setOffset(pull ? PANEL_START_PX : 0);
    // A04 and R01 stay in Vie's corner from the first frame; A02 flies in over the panel.
    settle(!pull);
    removeHook = renderer.addStepHook(() => {
      if (latest.current.closing) return;
      const clip = renderer.currentClip;
      if (clip !== entry.enter) return;
      if (pull) setOffset(panelOffsetPx(clip, renderer.currentTime));
      if (renderer.currentTime >= cue) say();
    });
    hurry.current = () => {
      if (renderer.currentClip === entry.enter) renderer.setTimeScale(HURRY);
    };
    renderer.play(entry.enter, {
      onEnd: () => {
        hurry.current = () => undefined;
        renderer.setTimeScale(1);
        setOffset(0);
        settle(true);
        say();
        if (latest.current.closing) return;
        if (entry.hold) renderer.play(entry.hold, { loop: true, fade: 0.2 });
        timers.push(
          window.setTimeout(() => {
            holdDone = true;
            freeze();
          }, HOLD_LOOP_MS),
        );
      },
    });

    return () => {
      removeHook?.();
      hurry.current = () => undefined;
      timers.forEach((t) => window.clearTimeout(t));
      // Re-run for the same popup (development double effects): start the entrance over.
      if (entered.current?.id === id && !entered.current.flat) entered.current = null;
    };
  }, [settled, ready, id, kind]);

  // Leaving: the voice stops, Vie plays its exit, the panel fades (CSS). The backend closes the
  // window shortly after.
  useEffect(() => {
    if (!closing) return;
    speech.current?.stop();
    speech.current = null;
    const renderer = vie.current;
    if (!renderer || !ready) return;
    renderer.setMouthSource(null);
    renderer.setTimeScale(1);
    const exit = noticeEntry(kind).exit;
    if (exit && !latest.current.reduced) renderer.play(exit, { fade: 0.15 });
  }, [closing, ready, kind]);

  const pull = use3d && !reduced && pullsPanel(kind);
  return (
    <div
      ref={stage}
      className="pop-stage"
      data-vie-phase={phase}
      data-pull={pull || undefined}
      data-await={(pull && !settled) || undefined}
      data-closing={closing || undefined}
    >
      {phase === 'off' || phase === 'failed' ? (
        <img className="pop-vie-still" src={fallbackSrc} alt="" aria-hidden="true" />
      ) : null}
      <div ref={panel} className="pop-panel" onPointerEnter={() => hurry.current()}>
        {children}
      </div>
    </div>
  );
}
