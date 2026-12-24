import { useCallback, useEffect, useLayoutEffect, useRef } from 'react';

import { useI18n } from '../../i18n';
import { CUE_WAIT_MS, type StartLine } from '../../vie/announcer';
import { leaveSetup, saySetupLine, translateSetupLine } from '../../vie/setupVoice';
import type { VieStageHandle } from '../../vie/useVieStage';
import { speakerFreeAt, type SetupLine } from '../../vie/voice';

/** For the whole setup: a line follows the language, and the greeting ends when the setup does. */
export function useSetupVoice({ director }: VieStageHandle): void {
  const { locale } = useI18n();
  useEffect(() => {
    const line = translateSetupLine(locale);
    if (line) director.current?.speak(line);
  }, [locale, director]);
  useEffect(() => leaveSetup, []);
}

/**
 * The line of one step. Vie's gesture starts it through the returned function; without a 3D Vie, or
 * when the gesture is cut, it starts on its own. Nothing starts once the step is left.
 */
export function useSetupLine({ phase, director }: VieStageHandle, line: SetupLine | null) {
  const { locale } = useI18n();
  const wanted = useRef({ line, locale });
  useLayoutEffect(() => {
    wanted.current = { line, locale };
    return () => {
      wanted.current = { line: null, locale };
    };
  }, [line, locale]);

  const start = useCallback<StartLine>(() => {
    const now = wanted.current;
    return now.line ? saySetupLine(now.line, now.locale) : null;
  }, []);

  useEffect(() => {
    if (!line || phase === 'loading') return undefined;
    let timer: number;
    const attempt = () => {
      const speech = start();
      if (speech) {
        director.current?.speak(speech);
        return;
      }
      // Another line, perhaps the popup window's, has the speaker: this one follows it.
      const now = Date.now();
      const freeAt = speakerFreeAt(now);
      if (freeAt > now) timer = window.setTimeout(attempt, freeAt - now);
    };
    timer = window.setTimeout(attempt, phase === 'ready' ? CUE_WAIT_MS : 0);
    return () => window.clearTimeout(timer);
  }, [line, phase, director, start]);

  return start;
}
