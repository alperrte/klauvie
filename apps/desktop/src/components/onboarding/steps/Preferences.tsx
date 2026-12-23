import { useEffect, useRef } from 'react';

import { useI18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import type { DeskDirector } from '../../../vie/deskDirector';
import { setVieSettings, useVieSettings, type VieActivity } from '../../../vie/settings';
import { SettingSwitch, VieActivityField, VieNicknameInput } from '../../../vie/VieSettingsFields';
import { hasVoice } from '../../../vie/voice';
import { PaperSays, PaperSlip } from '../../ui';
import type { StepProps } from '../Onboarding';
import { StepActions } from '../StepActions';

/** Vie greets a new nickname once the typing has stopped, not on every letter. */
const TYPING_PAUSE_MS = 900;

/** Step 2: Vie and the user get to know each other. Every choice is shown by Vie at once. */
export function Preferences({ flow, vie }: StepProps) {
  const { t } = useI18n();
  const { director } = vie;
  const { nickname, voice } = useVieSettings();
  const greeted = useRef(nickname);

  useEffect(() => {
    if (greeted.current === nickname) return undefined;
    const pause = window.setTimeout(() => {
      greeted.current = nickname;
      director.current?.react([CLIPS.wave]);
    }, TYPING_PAUSE_MS);
    return () => window.clearTimeout(pause);
  }, [nickname, director]);

  return (
    <>
      <div className="onb-name">
        <h1 className="onb-title" tabIndex={-1}>
          {t('onboarding.preferences.title')}
        </h1>
        <VieNicknameInput />
      </div>
      <div className="onb-voice">
        <div aria-live="polite">
          <PaperSlip tone="peach">
            <PaperSays>{t('onboarding.preferences.greeting', { nickname })}</PaperSays>
          </PaperSlip>
        </div>
        <SettingSwitch
          checked={voice}
          onChange={(next) => setVieSettings({ voice: next })}
          label={t('vieSettings.voice')}
          hint={t(hasVoice() ? 'vieSettings.voiceHint' : 'vieSettings.voicePreviewMissing')}
        />
      </div>
      <div className="onb-activity">
        <VieActivityField
          onPick={(activity) => {
            if (director.current) showPersonality(director.current, activity);
          }}
        />
      </div>
      <div className="onb-floor onb-footer">
        <StepActions flow={flow} nextLabel={t('onboarding.next')} skippable />
      </div>
    </>
  );
}

/** A short sample of how lively Vie is on each setting. */
function showPersonality(director: DeskDirector, activity: VieActivity): void {
  if (activity === 'quiet') director.react(['A07_Idle_Blink', 'A07_Idle_Tilt']);
  else if (activity === 'balanced') director.react(['A07_Idle_Paw']);
  else if (director.demo('E08_StarPlay') === 'noRoom') director.react([CLIPS.tickle]);
}
