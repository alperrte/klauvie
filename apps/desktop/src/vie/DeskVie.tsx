import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';

import type { NotificationItem, SessionView } from '../api/types';
import fallbackSrc from '../assets/vie/vie-fallback.webp';
import modelUrl from '../assets/vie/CH_Vie_anim.glb?url';
import { useUsageNotice } from '../api/useUsage';
import { useI18n } from '../i18n';
import { centerKind } from '../lib/center';
import { useReducedMotion } from '../lib/useReducedMotion';
import { DeskDirector, type DeskInputs } from './deskDirector';
import { dashboardMood, motionRules } from './director';
import { setVieDemoHandler } from './preview';
import { useVieSettings } from './settings';
import { markVoiced, previewSpeech, reserveSpeech } from './voice';
import { VieRenderer } from './VieRenderer';

/** A hidden window frees its GPU context after this long and gets it back when it shows again. */
export const RELEASE_AFTER_HIDDEN_MS = 30_000;
/** Receipts remembered as already seen (older ones are dropped; `voice` keeps its own record). */
const SEEN_LIMIT = 256;
/**
 * Only a notification this young gets a reaction. One that shows up later (a provider filter was
 * switched, the window was hidden when it came) is old news and stays silent.
 */
export const FRESH_MS = 15_000;

type Phase = 'loading' | 'ready' | 'failed' | 'off';

function webglAvailable(): boolean {
  return typeof window !== 'undefined' && typeof window.WebGLRenderingContext !== 'undefined';
}

/** The notification Vie reacts to: P1 before P2, then the newest. */
function headline(items: readonly NotificationItem[]): NotificationItem | undefined {
  return [...items].sort((a, b) =>
    a.priority === b.priority ? b.createdAt - a.createdAt : a.priority === 'p1' ? -1 : 1,
  )[0];
}

export interface DeskVieProps {
  notifications: readonly NotificationItem[];
  sessions: readonly SessionView[];
  now: number;
}

/**
 * Vie on the desk (KL-014G §3): the 3D model on a stage over the desk, or the still image when 3D
 * is off, WebGL is missing or the model is still loading. Purely decorative for assistive
 * technology: every fact is in the bubble and the notes.
 *
 * Notifications already on the desk when it mounts are never voiced; a new one gets Vie's
 * reaction and, when the voice setting is on, its one voice line.
 */
export function DeskVie({ notifications, sessions, now }: DeskVieProps) {
  const settings = useVieSettings();
  const systemReduced = useReducedMotion();
  const { locale } = useI18n();
  const stage = useRef<HTMLDivElement>(null);
  const anchor = useRef<HTMLDivElement>(null);
  const director = useRef<DeskDirector | null>(null);
  const use3d = settings.threeD && webglAvailable();
  const [phase, setPhase] = useState<Phase>(use3d ? 'loading' : 'off');

  const rules = motionRules(settings, systemReduced);
  const mood = dashboardMood(sessions, now);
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

    const onVisibility = () => {
      if (!renderer) return;
      window.clearTimeout(releaseTimer);
      if (document.hidden) {
        director.current?.setVisible(false);
        releaseTimer = window.setTimeout(() => renderer?.releaseGpu(), RELEASE_AFTER_HIDDEN_MS);
      } else {
        renderer.restoreGpu();
        director.current?.setVisible(true);
      }
    };
    const observer = new ResizeObserver(() => director.current?.layout());

    VieRenderer.create({ container, modelUrl })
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

  // The desk's layout follows the data; keep Vie standing in its anchor after every render.
  useLayoutEffect(() => {
    director.current?.layout();
  });

  // "Try the animations" in Vie's settings: only a ready 3D Vie answers. The voice follows the
  // current settings and language at the moment of the request.
  const voiceRef = useRef({ voice: settings.voice, locale });
  useLayoutEffect(() => {
    voiceRef.current = { voice: settings.voice, locale };
  }, [settings.voice, locale]);
  useEffect(() => {
    if (phase !== 'ready') return undefined;
    return setVieDemoHandler((demo) => {
      const target = director.current;
      if (!target) return 'unavailable';
      const { voice, locale: lang } = voiceRef.current;
      return target.demo(
        demo,
        voice
          ? (line) => previewSpeech({ locale: lang, provider: 'claude', line, enabled: true })
          : null,
      );
    });
  }, [phase]);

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

  // New notifications: the first set is the baseline (never voiced); later arrivals react once.
  const seen = useRef<Set<string> | null>(null);
  useEffect(() => {
    const unread = notifications.filter((n) => n.readAt === null && n.dismissedAt === null);
    if (seen.current === null) {
      seen.current = new Set(notifications.map((n) => n.receipt));
      return;
    }
    const known = seen.current;
    const cutoff = Date.now() - FRESH_MS;
    const fresh = unread.filter((n) => !known.has(n.receipt) && n.createdAt >= cutoff);
    for (const n of notifications) known.add(n.receipt);
    if (known.size > SEEN_LIMIT) seen.current = new Set([...known].slice(-SEEN_LIMIT));
    const top = headline(fresh);
    // A hidden window says nothing: the popup speaks for it, and Vie never repeats old news.
    if (!top || document.hidden) return;
    const kind = centerKind(top.kind);
    const speech = reserveSpeech({
      receipt: top.receipt,
      kind,
      provider: top.provider,
      locale,
      enabled: settings.voice,
    });
    // Notifications that arrived together are spoken once, as one.
    for (const n of fresh) markVoiced(n.receipt);
    if (director.current) director.current.notice(kind, speech?.start ?? null);
    else speech?.start();
  }, [notifications]); // eslint-disable-line react-hooks/exhaustive-deps

  // A plan limit notice: the toast says it, Vie only reacts, and never over a session's question.
  useUsageNotice((notice) => {
    if (!document.hidden) director.current?.limitNotice(notice.kind);
  });

  return (
    <>
      {use3d ? <div ref={stage} className="desk-stage" aria-hidden="true" /> : null}
      <div
        ref={anchor}
        className="desk-vie"
        aria-hidden="true"
        data-vie-phase={phase}
        onPointerDown={(event) => director.current?.pointerDown(event.nativeEvent)}
        onPointerMove={(event) => director.current?.pointerMove(event.nativeEvent)}
        onPointerUp={(event) => director.current?.pointerUp(event.nativeEvent)}
        onPointerCancel={() => director.current?.pointerCancel()}
        onLostPointerCapture={() => director.current?.pointerCancel()}
      >
        {phase !== 'ready' ? <img src={fallbackSrc} alt="" draggable={false} /> : null}
      </div>
    </>
  );
}
