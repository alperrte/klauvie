import { useEffect, useLayoutEffect, useRef } from 'react';

import type { NotificationItem, SessionView } from '../api/types';
import { useUsageNotice } from '../api/useUsage';
import { useI18n } from '../i18n';
import { centerKind } from '../lib/center';
import { dashboardMood } from './director';
import { setVieDemoHandler } from './preview';
import { useVieSettings } from './settings';
import { useVieStage } from './useVieStage';
import { VieStage } from './VieStage';
import { markVoiced, previewSpeech, reserveSpeech } from './voice';

/** Receipts remembered as already seen (older ones are dropped; `voice` keeps its own record). */
const SEEN_LIMIT = 256;
/**
 * Only a notification this young gets a reaction. One that shows up later (a provider filter was
 * switched, the window was hidden when it came) is old news and stays silent.
 */
export const FRESH_MS = 15_000;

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
  const { locale } = useI18n();
  const vie = useVieStage({ mood: dashboardMood(sessions, now) });
  const { director, phase } = vie;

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
  }, [phase, director]);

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

  return <VieStage vie={vie} />;
}
