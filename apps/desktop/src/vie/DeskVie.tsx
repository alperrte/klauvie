import { useEffect, useLayoutEffect, useRef } from 'react';

import type { SessionView } from '../api/types';
import { useI18n } from '../i18n';
import { announcer } from './announcer';
import { dashboardMood } from './director';
import { setVieDemoHandler } from './preview';
import { useVieSettings } from './settings';
import { useVieStage } from './useVieStage';
import { VieStage } from './VieStage';
import { previewSpeech } from './voice';

export interface DeskVieProps {
  sessions: readonly SessionView[];
  now: number;
}

/**
 * Vie on the desk (KL-014G §3): the 3D model on a stage over the desk, or the still image when 3D
 * is off, WebGL is missing or the model is still loading. Purely decorative for assistive
 * technology: every fact is in the bubble and the notes.
 *
 * It decides nothing about notifications: the announcer says which one is next, and this Vie acts
 * it out.
 */
export function DeskVie({ sessions, now }: DeskVieProps) {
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

  // The voice queue shows its notices here. Off this screen or in a hidden window it only speaks.
  useEffect(
    () =>
      announcer.attach((notice, start) => {
        const target = director.current;
        if (!target || document.hidden) return false;
        // A silent limit never cuts a session's notification.
        if (notice.limit && !start) target.limitNotice(notice.limit.kind);
        else target.notice(notice.kind, start);
        return true;
      }),
    [director],
  );

  return <VieStage vie={vie} />;
}
