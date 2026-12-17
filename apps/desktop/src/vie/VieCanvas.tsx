import { useEffect, useRef, useState } from 'react';

import fallbackSrc from '../assets/vie/vie-fallback.webp';
import modelUrl from '../assets/vie/CH_Vie.glb?url';
import { useReducedMotion } from '../lib/useReducedMotion';
import { VieRenderer, type VieGaze, type VieView } from './VieRenderer';

/** A hidden window frees its GPU context after this long and gets it back when it shows again. */
export const RELEASE_AFTER_HIDDEN_MS = 30_000;

export interface VieCanvasProps {
  /** Display size in CSS pixels (the mascot is square). */
  size: number;
  /** Accessible name. The caller supplies it from the i18n catalog. */
  label: string;
  /** Clip shown as a still pose when nothing plays, e.g. "EXP_Happy". Default: the rest pose. */
  pose?: string;
  /** Clip to play. Ignored (the still pose is shown) when reduced motion is on. */
  animation?: string;
  loop?: boolean;
  view?: VieView;
  /** Eye direction, -1..1 on both axes; omit or `null` for none. */
  gaze?: VieGaze | null;
  /** The user's 3D setting. `false` always shows the static image. */
  enabled?: boolean;
}

type Phase = 'loading' | 'ready' | 'failed';

/**
 * Vie as a small WebGL canvas with a static image as a fallback. The image shows while the model
 * loads, when WebGL is not available, when 3D is switched off, and never alongside a running canvas.
 */
export function VieCanvas({
  size,
  label,
  pose = 'REST',
  animation,
  loop = false,
  view = 'front',
  gaze = null,
  enabled = true,
}: VieCanvasProps) {
  const host = useRef<HTMLDivElement>(null);
  const vie = useRef<VieRenderer | null>(null);
  const [phase, setPhase] = useState<Phase>('loading');
  const reducedMotion = useReducedMotion();
  const use3d = enabled;

  // Create and destroy the renderer. Everything it owns is released in the cleanup.
  useEffect(() => {
    const container = host.current;
    if (!use3d || !container) return undefined;
    let cancelled = false;
    let created: VieRenderer | null = null;
    let releaseTimer: number | undefined;
    setPhase('loading');

    const onVisibility = () => {
      if (!created) return;
      window.clearTimeout(releaseTimer);
      if (document.hidden) {
        created.setActive(false);
        releaseTimer = window.setTimeout(() => created?.releaseGpu(), RELEASE_AFTER_HIDDEN_MS);
      } else {
        created.restoreGpu();
        created.setActive(true);
      }
    };

    VieRenderer.create({ container, modelUrl, view })
      .then((renderer) => {
        if (cancelled) {
          renderer.dispose();
          return;
        }
        created = renderer;
        vie.current = renderer;
        document.addEventListener('visibilitychange', onVisibility);
        if (document.hidden) onVisibility();
        setPhase('ready');
      })
      .catch(() => {
        if (!cancelled) setPhase('failed');
      });

    return () => {
      cancelled = true;
      window.clearTimeout(releaseTimer);
      document.removeEventListener('visibilitychange', onVisibility);
      created?.dispose();
      created = null;
      vie.current = null;
    };
  }, [use3d, view]);

  // Pose, animation and gaze follow the props once the model is ready.
  useEffect(() => {
    const renderer = vie.current;
    if (phase !== 'ready' || !renderer) return;
    if (animation && !reducedMotion) renderer.play(animation, loop);
    else renderer.showPose(pose);
  }, [phase, pose, animation, loop, reducedMotion]);

  useEffect(() => {
    const renderer = vie.current;
    if (phase !== 'ready' || !renderer) return;
    renderer.setGaze(reducedMotion ? null : gaze);
  }, [phase, gaze?.x, gaze?.y, reducedMotion]); // eslint-disable-line react-hooks/exhaustive-deps

  const showImage = !use3d || phase !== 'ready';
  return (
    <div
      className="relative shrink-0"
      role="img"
      aria-label={label}
      data-vie-phase={use3d ? phase : 'off'}
      // React sets the size through the CSSOM, which the production CSP (style-src 'self') allows.
      style={{ width: size, height: size }}
    >
      <div ref={host} className="absolute inset-0" />
      {showImage ? (
        <img
          src={fallbackSrc}
          alt=""
          draggable={false}
          className="absolute inset-0 h-full w-full object-contain"
        />
      ) : null}
    </div>
  );
}
