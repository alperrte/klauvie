import { useEffect } from 'react';

import { errorMessage } from '../../../api/client';
import type { ProviderId } from '../../../api/types';
import { useI18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import { providerGroups, type ProviderGroup } from '../../integrations/connection';
import { useTrust, type TrustState } from '../../integrations/useTrust';
import { PaperButton, PaperSlip, PROVIDER_NAME, ProviderMark } from '../../ui';
import { NoProviders } from '../NoProviders';
import type { StepProps } from '../Onboarding';
import { useProviderChoice } from '../providerChoice';
import { StepActions } from '../StepActions';

/** Step 5: who has to approve what, and in which order. It explains; it approves nothing. */
export function ProviderApproval({ flow, vie }: StepProps) {
  const { t } = useI18n();
  const { phase, director } = vie;
  const state = useTrust();
  const chosen = useProviderChoice() ?? [];
  const groups = state.trust
    ? providerGroups(state.trust).filter(({ provider }) => chosen.includes(provider))
    : [];
  const complete = groups.length > 0 && groups.every((group) => group.state === 'connected');
  const failure = state.error?.kind;

  useEffect(() => {
    if (phase === 'ready') {
      director.current?.react([CLIPS.thinkIn, CLIPS.thinkHold, CLIPS.thinkOut]);
    }
  }, [phase, director]);

  useEffect(() => {
    // The kind only: no path, no payload.
    if (failure) console.error(`Klauvie could not read the approvals: ${failure}`);
  }, [failure]);

  return (
    <>
      <div className="onb-intro">
        <h1 className="onb-title" tabIndex={-1}>
          {t('onboarding.approval.title')}
        </h1>
        <p>{t('onboarding.approval.body')}</p>
      </div>
      {chosen.length === 0 ? (
        <div className="onb-none">
          <NoProviders flow={flow} />
        </div>
      ) : (
        <>
          <svg className="onb-way" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
            <path d="M0 0C18 100 82 100 100 0" />
          </svg>
          <ol className="onb-stops">
            <li className="onb-permit">
              <PaperSlip tone="peach">
                <Stop number={1} title={t('onboarding.approval.provider.title')} />
                {chosen.map((provider) => (
                  <div key={provider} className="onb-permit-tool">
                    <Tool provider={provider} />
                    <p>{t(`onboarding.approval.provider.${provider}`)}</p>
                  </div>
                ))}
                {chosen.includes('codex') ? (
                  <p className="onb-permit-foot">{t('onboarding.approval.provider.yours')}</p>
                ) : null}
              </PaperSlip>
            </li>
            <li className="onb-activity-stop">
              <h2>{t('onboarding.approval.activity.title')}</h2>
              <p>{t('onboarding.approval.activity.body')}</p>
            </li>
            <li className="onb-permit">
              <PaperSlip tone="lavender">
                <Stop number={2} title={t('onboarding.approval.klauvie.title')} />
                <p>{t('onboarding.approval.klauvie.body')}</p>
                <States providers={chosen} groups={groups} {...state} />
              </PaperSlip>
            </li>
          </ol>
        </>
      )}
      <div className="onb-floor onb-footer">
        <StepActions flow={flow} nextLabel={t('onboarding.next')} unfinished={!complete} />
      </div>
    </>
  );
}

function Stop({ number, title }: { number: number; title: string }) {
  return (
    <h2>
      <span className="onb-stop-number">{number}</span> {title}
    </h2>
  );
}

function Tool({ provider }: { provider: ProviderId }) {
  return (
    <span className="paper-who">
      <ProviderMark provider={provider} surface="paper" />
      {PROVIDER_NAME[provider]}
    </span>
  );
}

/** Where each chosen tool stands now, in Rust's words. */
function States({
  providers,
  groups,
  trust,
  error,
  reload,
}: TrustState & { providers: readonly ProviderId[]; groups: readonly ProviderGroup[] }) {
  const i18n = useI18n();
  const { t } = i18n;
  if (error || trust?.loadFailed) {
    return (
      <div className="onb-permit-foot" role="status">
        <p>{error ? errorMessage(i18n, error) : t('integrations.trustLoadFailed.title')}</p>
        <PaperButton onClick={() => void reload()}>{t('common.retry')}</PaperButton>
      </div>
    );
  }
  return (
    <dl className="onb-permit-foot" aria-busy={trust === null}>
      {providers.map((provider) => {
        const state = groups.find((group) => group.provider === provider)?.state;
        return (
          <div key={provider}>
            <dt>
              <Tool provider={provider} />
            </dt>
            <dd>{state ? t(`integrations.state.${state}`) : null}</dd>
          </div>
        );
      })}
    </dl>
  );
}
