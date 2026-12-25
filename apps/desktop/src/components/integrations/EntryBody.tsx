import { useRef, useState } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type {
  AppError,
  ConfigurationRef,
  ConnectionStatus,
  SetupKind,
  SetupPlanView,
} from '../../api/types';
import { useI18n, type Translate } from '../../i18n';
import { Button, ConfirmDialog, useToast } from '../ui';
import { ApprovalDialog } from './ApprovalDialog';
import { capabilityLabel } from './capabilities';
import { unselectedEvents, type Entry } from './connection';
import { EntryDetails } from './EntryDetails';
import {
  AccountLimits,
  isApproved,
  limitSources,
  PluginLimits,
  reportsLimits,
  TerminalLimits,
} from './PlanLimits';
import { Row } from './Row';
import { SetupDialog } from './SetupDialog';
import { HEALTH_KEY } from './status';
import { useApproval } from './useApproval';
import { SETUP_DONE, type TrustRun } from './useTrustRun';

/** Statuses with more than one possible reason, which the last check can name. */
const EXPLAINED: ReadonlySet<ConnectionStatus> = new Set(['undetermined', 'problem']);

/** Statuses that show a hook may be there to take out, also without an approval. */
const REMOVABLE: ReadonlySet<ConnectionStatus> = new Set([
  'waitingForActivity',
  'approvalNeeded',
  'connected',
  'problem',
]);

/**
 * How things stand and what is missing. Codex asks for two separate approvals: its own hook
 * trust (its Hooks screen) decides whether the hook runs at all, Klauvie's approval decides
 * whether its events change state. Neither grants the other.
 */
function statusText(t: Translate, { provider, candidate, record, state }: Entry): string {
  if (state !== 'approvalNeeded') return t(`integrations.stateHint.${state}`);
  if (record) return t('integrations.stateHint.reapproval');
  if (provider === 'codex' && candidate?.health === 'verified')
    return t('integrations.codex.step1Done');
  return t('integrations.stateHint.approvalNeeded');
}

/** One configuration: how it stands, the step it needs, what it may do and how to undo it. */
export function EntryBody({ entry, actions }: { entry: Entry; actions: TrustRun }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const { trust, run } = actions;
  const status = useRef<HTMLParagraphElement>(null);
  const [plan, setPlan] = useState<SetupPlanView | null>(null);
  const [planning, setPlanning] = useState(false);
  const [withdrawing, setWithdrawing] = useState(false);
  const approval = useApproval(trust, status, () => show(t('toast.approved')));
  const busy = actions.busy || planning || approval.busy;

  const { provider, configurationId, candidate, record, state } = entry;
  const ref: ConfigurationRef = { provider, configurationId };
  const health = candidate?.health;
  const canApprove = candidate?.liveVerified ?? false;
  const canSetUp = health === 'needsRepair' || health === 'disconnected';
  const canCheck = candidate !== null && (state !== 'approvalNeeded' || record !== null);
  const canRemove = record !== null || (candidate !== null && REMOVABLE.has(state));
  const addable = unselectedEvents(entry);
  const asking = trust.trust?.claudeLimits ?? 'unavailable';
  const limits = candidate && limitSources(candidate, isApproved(entry), asking);

  const showFailure = (error: AppError) => show(errorMessage(i18n, error));
  const prepareSetup = (kind: SetupKind, onFailure = showFailure) => {
    setPlanning(true);
    api
      .planProviderSetup(ref, kind)
      .then(setPlan, (thrown: unknown) => onFailure(toAppError(thrown)))
      .finally(() => setPlanning(false));
  };
  // Hooks and approval go together. Where the hooks are gone already, or their file cannot be
  // changed, the approval alone can still be withdrawn.
  const prepareRemoval = () => {
    if (!candidate) {
      setWithdrawing(true);
      return;
    }
    prepareSetup('removeHooks', (error) => {
      const gone = error.kind === 'setup' && error.reason === 'nothingToChange';
      if (!record || !gone) showFailure(error);
      if (record) setWithdrawing(true);
    });
  };
  // The button that was used is often gone afterwards; the new status is what matters then.
  const showStatus = () =>
    requestAnimationFrame(() => {
      if (document.activeElement === document.body) status.current?.focus({ preventScroll: true });
    });
  // A plan works once, so the dialog closes whether or not it could be applied.
  const confirmSetup = ({ planId, kind }: SetupPlanView) => {
    setPlan(null);
    run(() => api.applyProviderSetup(planId), SETUP_DONE[kind], showStatus);
  };
  const withdraw = () => {
    setWithdrawing(false);
    run(() => api.revokePanelTrust(ref), 'toast.revoked', showStatus);
  };
  const terminal = limits?.terminal && (
    <TerminalLimits
      state={limits.terminal}
      approved={isApproved(entry)}
      disabled={busy}
      onSetup={prepareSetup}
    />
  );
  const terminalBroken = limits?.terminal === 'outdated';

  return (
    <>
      <p ref={status} tabIndex={-1} className="intg-status">
        {statusText(t, entry)}
      </p>
      {EXPLAINED.has(state) && health && health !== 'notChecked' && (
        <p className="intg-hint">
          <b>{t(`${HEALTH_KEY[health]}.label`)}</b> {t(`${HEALTH_KEY[health]}.hint`)}
        </p>
      )}
      {provider === 'codex' && state === 'waitingForActivity' && (
        <p className="intg-hint">{t('integrations.codex.twoApprovals')}</p>
      )}
      {candidate && canApprove && state === 'approvalNeeded' && (
        <Button
          size="sm"
          variant="primary"
          className="intg-next"
          disabled={busy}
          onClick={() => approval.ask(candidate)}
        >
          {t(record ? 'integrations.action.reapprove' : 'integrations.action.connect')}
        </Button>
      )}
      {canSetUp && (
        <Button
          size="sm"
          variant="primary"
          className="intg-next"
          disabled={busy}
          onClick={() => prepareSetup('repairHooks')}
        >
          {t(
            health === 'needsRepair' ? 'integrations.action.repair' : 'integrations.action.addHook',
          )}
        </Button>
      )}
      {candidate?.timeLimitOutdated && (
        <>
          <p className="intg-hint">{t('integrations.timeLimit')}</p>
          <Button
            size="sm"
            className="intg-next"
            disabled={busy}
            onClick={() => prepareSetup('repairHooks')}
          >
            {t('integrations.action.renewTimeLimit')}
          </Button>
        </>
      )}
      {record && (
        <Row
          title={t('integrations.permissions.title')}
          action={
            candidate && canApprove && state === 'connected' ? (
              <Button size="sm" disabled={busy} onClick={() => approval.ask(candidate, record)}>
                {t('integrations.permissions.change')}
              </Button>
            ) : null
          }
        >
          {record.active.length > 0 ? (
            <ul className="intg-events">
              {record.active.map((capability) => (
                <li key={capability}>{capabilityLabel(t, capability)}</li>
              ))}
            </ul>
          ) : (
            <p>{t('integrations.permissions.none')}</p>
          )}
          {addable.length > 0 && (
            <p>
              {t('integrations.addable', {
                events: addable.map((c) => capabilityLabel(t, c)).join(', '),
              })}
            </p>
          )}
          {state === 'connected' && !canApprove && (
            <p>{t('integrations.permissions.verifyFirst')}</p>
          )}
        </Row>
      )}
      {limits?.plugin && (
        <PluginLimits
          state={limits.plugin}
          approved={isApproved(entry)}
          disabled={busy}
          onSetup={prepareSetup}
        />
      )}
      {limits?.account && <AccountLimits reading={asking === 'on'} disabled={busy} run={run} />}
      {terminalBroken && terminal}
      {(canCheck || canRemove) && (
        <div className="intg-acts">
          {canCheck && (
            <Button
              size="sm"
              disabled={busy || health === 'checking'}
              onClick={() => run(() => api.checkPanelTrust(ref))}
            >
              {t(
                health === 'checking'
                  ? 'integrations.state.checking'
                  : health === 'notChecked'
                    ? 'integrations.check'
                    : 'integrations.recheck',
              )}
            </Button>
          )}
          {canRemove && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={prepareRemoval}>
              {t('integrations.remove.ask')}
            </Button>
          )}
        </div>
      )}
      <EntryDetails entry={entry}>{!terminalBroken && terminal}</EntryDetails>
      <ApprovalDialog approval={approval} />
      {withdrawing && (
        <ConfirmDialog
          title={t('integrations.remove.group')}
          confirmLabel={t('integrations.remove.confirm')}
          onConfirm={withdraw}
          onCancel={() => setWithdrawing(false)}
        >
          <p>{t('integrations.remove.body')}</p>
        </ConfirmDialog>
      )}
      {plan && (
        <SetupDialog
          plan={plan}
          busy={actions.busy}
          limitsStay={candidate !== null && reportsLimits(candidate)}
          onConfirm={() => confirmSetup(plan)}
          onCancel={() => setPlan(null)}
        />
      )}
    </>
  );
}
