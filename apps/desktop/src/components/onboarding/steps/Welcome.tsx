import { useEffect, useId, useRef } from 'react';

import { LANGUAGE_NAMES, LOCALES, setLanguagePreference, useI18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import { PaperSays, PaperSlip } from '../../ui';
import type { StepProps } from '../Onboarding';
import { StepActions } from '../StepActions';

/** Step 1: Vie says hello, and the language is picked before anything has to be read. */
export function Welcome({ flow, vie }: StepProps) {
  const { t } = useI18n();
  const { phase, director } = vie;
  // Vie wakes up only the first time; back on this step the wave is enough.
  const awake = useRef(phase === 'ready');

  useEffect(() => {
    if (phase !== 'ready') return;
    director.current?.react(awake.current ? [CLIPS.wave] : [CLIPS.wakeUp, CLIPS.wave]);
  }, [phase, director]);

  return (
    <>
      <div className="onb-hello">
        <LanguageChoice />
        <h1 className="onb-title" tabIndex={-1}>
          {t('onboarding.welcome.title')}
        </h1>
        <p className="onb-lead">{t('onboarding.welcome.body')}</p>
        <StepActions flow={flow} nextLabel={t('onboarding.welcome.start')} />
      </div>
      <div className="onb-slogan" lang="en">
        <PaperSlip tone="peach">
          <PaperSays>{t('onboarding.welcome.slogan')}</PaperSays>
        </PaperSlip>
      </div>
      <p className="onb-floor onb-trust">{t('onboarding.welcome.trust')}</p>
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
          {LANGUAGE_NAMES[value]}
        </label>
      ))}
    </fieldset>
  );
}
