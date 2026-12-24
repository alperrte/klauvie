import { useEffect, useId, useRef } from 'react';

import { LANGUAGE_NAMES, LOCALES, setLanguagePreference, useI18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import { Flag, PaperSays, PaperSlip } from '../../ui';
import type { StepProps } from '../Onboarding';
import { StepActions } from '../StepActions';
import { useSetupLine } from '../useSetupVoice';

/** Step 1: Vie stands inside its own greeting. */
export function Welcome({ flow, vie }: StepProps) {
  const { t } = useI18n();
  const { phase, director } = vie;
  // Vie wakes up only the first time; back on this step the wave is enough.
  const awake = useRef(phase === 'ready');
  const greet = useSetupLine(vie, 'setup_welcome');

  useEffect(() => {
    if (phase !== 'ready') return;
    director.current?.react(awake.current ? [CLIPS.wave] : [CLIPS.wakeUp, CLIPS.wave], greet);
  }, [phase, director, greet]);

  return (
    <>
      <h1 className="onb-title onb-hello" tabIndex={-1}>
        <span>{t('onboarding.welcome.hello')}</span> <span>{t('onboarding.welcome.name')}</span>
      </h1>
      <div className="onb-slogan" lang="en">
        <PaperSlip tone="peach">
          <PaperSays>{t('onboarding.welcome.slogan')}</PaperSays>
        </PaperSlip>
      </div>
      <div className="onb-start">
        <p className="onb-lead">{t('onboarding.welcome.body')}</p>
        <StepActions flow={flow} nextLabel={t('onboarding.welcome.start')} />
        <p className="onb-trust">{t('onboarding.welcome.trust')}</p>
      </div>
      <LanguageChoice />
    </>
  );
}

function LanguageChoice() {
  const { t, locale } = useI18n();
  const name = useId();
  return (
    <fieldset className="onb-language">
      <legend className="sr-only">{t('language.label')}</legend>
      {LOCALES.map((value) => (
        <label key={value} lang={value}>
          <input
            type="radio"
            name={name}
            value={value}
            checked={value === locale}
            onChange={() => setLanguagePreference(value)}
          />
          <Flag locale={value} />
          {LANGUAGE_NAMES[value]}
        </label>
      ))}
    </fieldset>
  );
}
