import { useEffect, useRef, useState } from 'react';
import { RefreshCw } from 'lucide-react';

import { api, errorMessage } from '../../../api/client';
import type { ConnectionStatus, TrustCandidateView } from '../../../api/types';
import { useI18n } from '../../../i18n';
import { CLIPS } from '../../../vie/director';
import type { ProviderGroup } from '../../integrations/connection';
import { Button, PaperSays, PaperSlip, PROVIDER_NAME, ProviderMark } from '../../ui';
import { ApprovalDialog } from '../../integrations/ApprovalDialog';
import { NoProviders } from '../NoProviders';
import type { StepProps } from '../Onboarding';
import { StepActions } from '../StepActions';
import { TestMessage } from '../TestMessage';
import { approvable, useApproval } from '../../integrations/useApproval';
import {
  awaitsActivity,
  isConnected,
  isLive,
  useChosenConnections,
  useFollowed,
  type ChosenConnections,
} from '../useChosenConnections';
import { WIRE } from '../wire';

const THINKING = [CLIPS.thinkIn, CLIPS.thinkHold, CLIPS.thinkOut];

/** Step 6: whether each chosen tool really reaches Klauvie. Every state is Rust's. */
export function Verification({ flow, vie }: StepProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { phase, director } = vie;
  const connections = useChosenConnections();
  const { chosen, groups, trust, unreadable } = connections;
  const { apply, reload, error } = trust;
  const again = useRef<HTMLButtonElement>(null);
  const approval = useApproval(trust, again);
  const [asking, setAsking] = useState(false);
  const none = chosen.length === 0;
  const busy = asking || (groups?.some(({ state }) => state === 'checking') ?? false);
  const complete = groups !== null && groups.length > 0 && groups.every(isConnected);

  useFollowed(connections);

  useEffect(() => {
    if (phase !== 'ready' || none) return;
    director.current?.react(complete ? [CLIPS.wave] : THINKING);
  }, [phase, none, complete, director]);

  const recheck = async () => {
    setAsking(true);
    director.current?.react(THINKING);
    const found = (groups ?? []).flatMap(({ main }) => (main?.candidate ? [main] : []));
    if (found.length === 0) await reload();
    for (const { provider, configurationId } of found) {
      await apply(() => api.checkPanelTrust({ provider, configurationId }));
    }
    setAsking(false);
  };

  return (
    <>
      <div className="onb-intro">
        <h1 className="onb-title" tabIndex={-1}>
          {t('onboarding.verification.title')}
        </h1>
        <p>{t('onboarding.verification.body')}</p>
      </div>
      <div className="onb-found" aria-live="polite">
        <PaperSlip tone="lavender">
          <PaperSays>{t(noteFor(connections, busy))}</PaperSays>
        </PaperSlip>
      </div>
      <div className="onb-lines" aria-busy={busy || (groups === null && !unreadable)}>
        {none ? (
          <NoProviders flow={flow} />
        ) : (
          <>
            {groups ? (
              <ul>
                {groups.map((group) => (
                  <Line key={group.provider} group={group} onApprove={approval.ask} />
                ))}
              </ul>
            ) : null}
            <p className="onb-scan-error" role="status">
              {error
                ? errorMessage(i18n, error)
                : unreadable
                  ? t('integrations.trustLoadFailed.title')
                  : null}
            </p>
            <Button
              ref={again}
              className="onb-recheck"
              icon={RefreshCw}
              disabled={busy}
              onClick={() => void recheck()}
            >
              {t('integrations.recheck')}
            </Button>
            {groups?.some(awaitsHook) ? <TestMessage /> : null}
          </>
        )}
      </div>
      <div className="onb-floor onb-footer">
        <StepActions flow={flow} nextLabel={t('onboarding.next')} unfinished={!complete} />
      </div>
      <ApprovalDialog approval={approval} />
    </>
  );
}

/** Vie's one sentence about the connections: never better news than the worst line below it. */
function noteFor({ chosen, groups, unreadable }: ChosenConnections, busy: boolean) {
  if (chosen.length === 0) return 'onboarding.connections.waiting';
  if (busy) return 'onboarding.providers.scanning';
  if (unreadable) return 'onboarding.verification.note.failed';
  if (!groups) return 'onboarding.providers.scanning';
  const some = (...states: ConnectionStatus[]) =>
    groups.some(({ state }) => states.includes(state));
  if (some('problem')) return 'onboarding.verification.note.problem';
  if (some('undetermined')) return 'onboarding.verification.note.unsure';
  if (groups.every(isLive)) return 'onboarding.verification.note.live';
  if (groups.every(isConnected)) return 'onboarding.verification.note.connected';
  if (some('connected', 'approvalNeeded', 'waitingForActivity')) {
    return 'onboarding.verification.note.almost';
  }
  return 'onboarding.verification.note.missing';
}

/** The hook is known to be in place, so a message of the user's own would arrive. */
const awaitsHook = (group: ProviderGroup) =>
  group.state !== 'undetermined' && awaitsActivity(group);

/** One tool's line to Vie: how it is, whether it was heard, and what comes next. */
function Line({
  group,
  onApprove,
}: {
  group: ProviderGroup;
  onApprove: (candidate: TrustCandidateView) => void;
}) {
  const { t } = useI18n();
  const { provider, state, main } = group;
  const name = { provider: PROVIDER_NAME[provider] };
  const live = isLive(group);
  const candidate = approvable(group);
  const next = state === 'approvalNeeded' && !candidate ? 'approvalLater' : state;
  return (
    <li className="onb-line" data-wire={WIRE[state]}>
      <div className="onb-part-line">
        <ProviderMark provider={provider} size={36} />
        <h2>{name.provider}</h2>
        <span className="onb-wire" aria-hidden="true" />
      </div>
      <p className="onb-line-state">
        {t(`integrations.state.${state}`)}{' '}
        {state === 'connected' ? (
          <span className="onb-live" data-live={live || undefined}>
            {t(live ? 'onboarding.verification.live' : 'onboarding.verification.notLive')}
          </span>
        ) : null}
      </p>
      <p>
        {t(`onboarding.verification.next.${next}`, name)}{' '}
        {state === 'waitingForActivity' && main?.candidate?.providerReviewMayBeRequired
          ? t('onboarding.verification.review', name)
          : null}
      </p>
      {candidate ? (
        <Button className="onb-line-act" variant="primary" onClick={() => onApprove(candidate)}>
          {t('onboarding.approve.action', name)}
        </Button>
      ) : null}
    </li>
  );
}
