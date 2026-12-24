import { useEffect, useRef, useState } from 'react';

import { errorMessage } from '../../../api/client';
import type { ProviderId } from '../../../api/types';
import { useI18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import type { ProviderGroup } from '../../integrations/connection';
import type { TrustState } from '../../integrations/useTrust';
import { PaperButton, PaperSlip, PROVIDER_NAME, ProviderMark } from '../../ui';
import { ApprovalDialog } from '../../integrations/ApprovalDialog';
import { NoProviders } from '../NoProviders';
import type { StepProps } from '../Onboarding';
import { StepActions } from '../StepActions';
import { approvable, useApproval } from '../../integrations/useApproval';
import { isConnected, useChosenConnections, useFollowed } from '../useChosenConnections';
import { WatchDialog } from '../WatchDialog';

/** Step 5: who has to approve what, and in which order. Klauvie's own approval opens
 * here once a real event has verified the connection; nothing is approved without the dialog. */
export function ProviderApproval({ flow, vie }: StepProps) {
  const { t } = useI18n();
  const { phase, director } = vie;
  const connections = useChosenConnections();
  const { chosen, groups, trust } = connections;
  useFollowed(connections);
  const watch = useRef<HTMLButtonElement>(null);
  const approval = useApproval(trust, watch);
  const [watching, setWatching] = useState(false);
  const complete = groups !== null && groups.length > 0 && groups.every(isConnected);

  useEffect(() => {
    if (phase === 'ready') {
      director.current?.react([CLIPS.thinkIn, CLIPS.thinkHold, CLIPS.thinkOut]);
    }
  }, [phase, director]);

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
                <States providers={chosen} groups={groups ?? []} {...trust} />
                <div className="onb-permit-acts">
                  {(groups ?? []).map((group) => {
                    const candidate = approvable(group);
                    return candidate ? (
                      <PaperButton key={group.provider} onClick={() => approval.ask(candidate)}>
                        {t('onboarding.approve.action', {
                          provider: PROVIDER_NAME[group.provider],
                        })}
                      </PaperButton>
                    ) : null;
                  })}
                  <PaperButton ref={watch} onClick={() => setWatching(true)}>
                    {t('onboarding.watch.action')}
                  </PaperButton>
                </div>
              </PaperSlip>
            </li>
          </ol>
        </>
      )}
      <div className="onb-floor onb-footer">
        <StepActions flow={flow} nextLabel={t('onboarding.next')} unfinished={!complete} />
      </div>
      <ApprovalDialog approval={approval} />
      {watching ? (
        <WatchDialog providers={chosen} groups={groups ?? []} onClose={() => setWatching(false)} />
      ) : null}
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
