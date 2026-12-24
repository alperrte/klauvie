import { useEffect, useRef } from 'react';

import { useI18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import { useVieSettings } from '../../../vie/settings';
import { hasVoice } from '../../../vie/voice';
import { PROVIDER_NAME, ProviderMark } from '../../ui';
import type { StepProps } from '../Onboarding';
import { StepActions } from '../StepActions';
import {
  isConnected,
  isLive,
  useChosenConnections,
  type ChosenConnections,
} from '../useChosenConnections';
import { useSetupLine } from '../useSetupVoice';
import { WIRE } from '../wire';

/** Above this many characters the greeting is set smaller, so that names do not break. */
const LONG_NICKNAME = 12;

/**
 * Step 7: the tools on one side of Vie, the user on the other. Vie celebrates only a connection
 * that a real event has verified in this run; otherwise it says what is still open.
 */
export function Celebration({ flow, vie }: StepProps) {
  const { t } = useI18n();
  const { phase, director } = vie;
  const { nickname, activity, voice } = useVieSettings();
  const connections = useChosenConnections();
  const { chosen, groups, unreadable } = connections;
  const known = groups !== null || unreadable;
  const live = groups?.some(isLive) ?? false;
  const ready = groups?.some(isConnected) ?? false;
  const reacted = useRef(false);
  // Without a connection there is nothing to promise: Vie waves and stays silent.
  const say = useSetupLine(vie, live ? 'setup_verified' : ready ? 'setup_ready' : null);

  useEffect(() => {
    if (phase !== 'ready' || !known || reacted.current) return;
    reacted.current = true;
    director.current?.react([live ? CLIPS.celebrate : CLIPS.wave], say);
  }, [phase, known, live, director, say]);

  const title = ready ? 'ready' : 'almost';
  return (
    <>
      <h1
        className="onb-title onb-hello onb-together"
        tabIndex={-1}
        data-known={known || undefined}
        data-long={nickname.length > LONG_NICKNAME || undefined}
      >
        <span>{t(`onboarding.celebration.${title}.start`)}</span>{' '}
        <span>{t(`onboarding.celebration.${title}.end`, { nickname })}</span>
      </h1>
      <ul className="onb-ends" aria-label={t('onboarding.celebration.tools')}>
        {chosen.map((provider) => {
          const state = groups?.find((group) => group.provider === provider)?.state;
          return (
            <li key={provider} data-wire={state ? WIRE[state] : 'open'}>
              <ProviderMark provider={provider} size={24} />
              <span>
                <strong>{PROVIDER_NAME[provider]}</strong>
                <span>
                  {state
                    ? t(`integrations.state.${state}`)
                    : unreadable
                      ? t('integrations.state.undetermined')
                      : null}
                </span>
              </span>
              <span className="onb-wire" aria-hidden="true" />
            </li>
          );
        })}
        {chosen.length === 0 ? (
          <li data-wire="cut">
            <span>{t('onboarding.celebration.noTools')}</span>
            <span className="onb-wire" aria-hidden="true" />
          </li>
        ) : null}
      </ul>
      <div className="onb-ends" data-side="you" data-wire="whole">
        <span className="onb-wire" aria-hidden="true" />
        <span>
          <strong>{nickname}</strong>
          <span>
            {t('onboarding.celebration.activity', {
              activity: t(`vieSettings.activity.${activity}`),
            })}
          </span>
          {hasVoice() ? (
            <span>
              {t(voice ? 'onboarding.celebration.voiceOn' : 'onboarding.celebration.voiceOff')}
            </span>
          ) : null}
        </span>
      </div>
      <div className="onb-start">
        <p className="onb-lead" role="status">
          {known ? t(leadFor(connections)) : null}
        </p>
        <StepActions
          flow={flow}
          onNext={flow.complete}
          nextLabel={t('onboarding.celebration.open')}
        />
        <p className="onb-trust">{t('onboarding.celebration.later')}</p>
      </div>
    </>
  );
}

function leadFor({ chosen, groups }: ChosenConnections) {
  if (chosen.length === 0) return 'onboarding.celebration.lead.noTools';
  if (!groups) return 'onboarding.celebration.lead.unreadable';
  const missing = !groups.every(isConnected);
  if (groups.some(isLive)) {
    return missing ? 'onboarding.celebration.lead.liveSome' : 'onboarding.celebration.lead.live';
  }
  if (groups.some(isConnected)) {
    return missing
      ? 'onboarding.celebration.lead.connectedSome'
      : 'onboarding.celebration.lead.connected';
  }
  return 'onboarding.celebration.lead.none';
}
