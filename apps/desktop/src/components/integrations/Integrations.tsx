import { useId, useState, type FormEvent } from 'react';
import {
  CircleAlert,
  CircleCheck,
  CircleDashed,
  CircleQuestionMark,
  Hourglass,
  LoaderCircle,
  ShieldQuestion,
  type LucideIcon,
} from 'lucide-react';

import { api, errorMessage, toAppError } from '../../api/client';
import type {
  Capability,
  ConnectionHealth,
  ConnectionStatus,
  ConfigurationRef,
  Scope,
  SetupKind,
  SetupPlanView,
  StatusLine,
  Surface,
  TrustCandidateView,
  TrustRecordView,
  TrustView,
} from '../../api/types';
import { useI18n, type I18n, type MessageKey, type Translate } from '../../i18n';
import { cn } from '../../lib/cn';
import { absolute } from '../../lib/time';
import {
  Button,
  ConfirmDialog,
  EmptyState,
  Icon,
  PROVIDER_NAME,
  ProviderMark,
  useToast,
} from '../ui';
import { surfaceLabel } from '../dashboard/actions';
import { providerGroups, unselectedEvents, type Entry, type ProviderGroup } from './connection';
import type { TrustState } from './useTrust';

const CAPABILITY_KEY = {
  stop: 'capability.stop',
  claudeWrite: 'capability.claudeWrite',
  claudePermissionRequest: 'capability.claudePermissionRequest',
  claudeAskUserQuestion: 'capability.claudeAskUserQuestion',
  codexRequestUserInput: 'capability.codexRequestUserInput',
  subagents: 'capability.subagents',
  interrupt: 'capability.interrupt',
} as const satisfies Record<Capability, MessageKey>;

export function capabilityLabel(t: Translate, capability: Capability): string {
  return t(CAPABILITY_KEY[capability]);
}

const SCOPE_KEY = {
  user: 'integrations.scope.user',
  project: 'integrations.scope.project',
} as const satisfies Record<Scope, MessageKey>;

interface StateSpec {
  icon: LucideIcon;
  tone: string;
}

/** Colour never stands alone: each status has its own icon and text. */
const STATE: Record<ConnectionStatus, StateSpec> = {
  notInstalled: { icon: CircleDashed, tone: 'text-ink-muted' },
  undetermined: { icon: CircleQuestionMark, tone: 'text-ink-muted' },
  checking: { icon: LoaderCircle, tone: 'text-active' },
  waitingForActivity: { icon: Hourglass, tone: 'text-warning' },
  approvalNeeded: { icon: ShieldQuestion, tone: 'text-warning' },
  connected: { icon: CircleCheck, tone: 'text-active' },
  problem: { icon: CircleAlert, tone: 'text-error' },
};

const HEALTH_KEY = {
  notChecked: 'integrations.health.notChecked',
  checking: 'integrations.health.checking',
  configured: 'integrations.health.configured',
  verified: 'integrations.health.verified',
  needsRepair: 'integrations.health.needsRepair',
  unknown: 'integrations.health.unknown',
  disconnected: 'integrations.health.disconnected',
} as const satisfies Record<ConnectionHealth, string>;

/** Statuses whose reason the last check can name. */
const EXPLAINED: ReadonlySet<ConnectionStatus> = new Set([
  'notInstalled',
  'undetermined',
  'problem',
  'waitingForActivity',
]);

const SETUP_DONE = {
  repairHooks: 'toast.repaired',
  installStatusLine: 'toast.limitsOn',
  removeStatusLine: 'toast.limitsOff',
} as const satisfies Record<SetupKind, MessageKey>;

/** Runs one trust request. On success it shows `done` and calls `onSuccess` (a form closes). */
type Run = (
  request: () => Promise<TrustView>,
  done?: 'toast.approved' | 'toast.revoked' | (typeof SETUP_DONE)[SetupKind],
  onSuccess?: () => void,
) => void;

function StatePill({ state }: { state: ConnectionStatus }) {
  const { t } = useI18n();
  const spec = STATE[state];
  return (
    <span className={cn('intg-pill', `intg-pill-${state}`)}>
      <Icon icon={spec.icon} size={15} className={cn('intg-pill-icon', spec.tone)} />
      {t(`integrations.state.${state}`)}
    </span>
  );
}

function ApprovalForm({
  candidate,
  current,
  busy,
  onApprove,
  onCancel,
}: {
  candidate: TrustCandidateView;
  /** The valid approval being updated. Only what it already covers starts selected. */
  current: TrustRecordView | null;
  busy: boolean;
  onApprove: (surface: Surface, capabilities: Capability[]) => void;
  onCancel: () => void;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const id = useId();
  const approvedOn = (value: Surface | null): ReadonlySet<Capability> =>
    new Set(current && value === current.surface ? current.selected : []);
  const [surface, setSurface] = useState<Surface | null>(current?.surface ?? null);
  const [chosen, setChosen] = useState(() => approvedOn(surface));
  const allowed = surface
    ? candidate.capabilities.filter((option) => option[surface]).map((o) => o.capability)
    : [];
  const pending = surface
    ? candidate.capabilities.filter((option) => !option[surface]).map((o) => o.capability)
    : [];
  const selected = allowed.filter((capability) => chosen.has(capability));
  const ready = surface !== null && selected.length > 0 && !busy;

  const choose = (next: Surface) => {
    setSurface(next);
    setChosen(approvedOn(next)); // Nothing the user has not approved there is ever preselected.
  };
  const toggle = (capability: Capability) =>
    setChosen((current) => {
      const next = new Set(current);
      if (next.has(capability)) next.delete(capability);
      else next.add(capability);
      return next;
    });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (ready) onApprove(surface, selected);
  };

  return (
    <form className="intg-form" onSubmit={submit} aria-label={t('integrations.form.label')}>
      <fieldset>
        <legend>{t('integrations.form.surfaceLegend')}</legend>
        {(['vsCodePanel', 'cli'] as const).map((value) => (
          <label key={value} className="intg-choice">
            <input
              type="radio"
              name={`${id}-surface`}
              value={value}
              checked={surface === value}
              onChange={() => choose(value)}
            />
            {surfaceLabel(i18n, value)}
          </label>
        ))}
      </fieldset>
      {surface && (
        <fieldset>
          <legend>{t('integrations.form.eventsLegend')}</legend>
          {allowed.length === 0 && (
            <p className="intg-note">{t('integrations.form.noneVerified')}</p>
          )}
          {allowed.map((capability) => (
            <label key={capability} className="intg-choice">
              <input
                type="checkbox"
                checked={chosen.has(capability)}
                onChange={() => toggle(capability)}
              />
              {capabilityLabel(t, capability)}
            </label>
          ))}
          {pending.length > 0 && (
            <ul className="intg-pending" aria-label={t('integrations.form.pendingLabel')}>
              {pending.map((capability) => (
                <li key={capability}>
                  {capabilityLabel(t, capability)} ·{' '}
                  <span>{t('integrations.form.pendingItem')}</span>
                </li>
              ))}
            </ul>
          )}
        </fieldset>
      )}
      <p className="intg-note">{t('integrations.form.note')}</p>
      <div className="intg-acts">
        <Button type="submit" size="sm" variant="primary" disabled={!ready}>
          {candidate.trusted ? t('integrations.form.update') : t('integrations.form.approve')}
        </Button>
        <Button size="sm" variant="ghost" onClick={onCancel}>
          {t('integrations.cancel')}
        </Button>
      </div>
    </form>
  );
}

/** Surfaces the contract allows any event on, for the "supported surface" line. */
function supportedSurfaces(i18n: I18n, entry: Entry): string {
  if (entry.record?.surface && entry.state === 'connected')
    return i18n.t('integrations.declared', { surface: surfaceLabel(i18n, entry.record.surface) });
  const options = entry.candidate?.capabilities ?? [];
  const surfaces = (['vsCodePanel', 'cli'] as const).filter((surface) =>
    options.some((option) => option[surface]),
  );
  return surfaces.length > 0
    ? surfaces.map((surface) => surfaceLabel(i18n, surface)).join(', ')
    : i18n.t('common.none');
}

/** Events that produce state now, or that approval could allow. */
function eventsLine(
  t: Translate,
  entry: Entry,
): { label: 'integrations.facts.monitored' | 'integrations.facts.allowed'; value: string } {
  if (entry.state === 'connected' && entry.record)
    return {
      label: 'integrations.facts.monitored',
      value: entry.record.active.map((c) => capabilityLabel(t, c)).join(', '),
    };
  const allowed = (entry.candidate?.capabilities ?? [])
    .filter((option) => option.vsCodePanel || option.cli)
    .map((option) => capabilityLabel(t, option.capability));
  return {
    label: 'integrations.facts.allowed',
    value: allowed.join(', ') || t('common.none'),
  };
}

/** Names the file and the effect of one prepared change. Confirming applies exactly this plan. */
const SETUP_TITLE = {
  repairHooks: 'integrations.setup.title',
  installStatusLine: 'integrations.limits.installTitle',
  removeStatusLine: 'integrations.limits.removeTitle',
} as const satisfies Record<SetupKind, MessageKey>;

const OWN_STATUS_LINE = {
  repairHooks: 'integrations.limits.ownKept',
  installStatusLine: 'integrations.limits.ownKept',
  removeStatusLine: 'integrations.limits.ownRestored',
} as const satisfies Record<SetupKind, MessageKey>;

function SetupDialog({
  plan,
  busy,
  onConfirm,
  onCancel,
}: {
  plan: SetupPlanView;
  busy: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const { t } = useI18n();
  return (
    <ConfirmDialog
      title={t(SETUP_TITLE[plan.kind])}
      confirmLabel={t('integrations.setup.confirm')}
      busy={busy}
      onConfirm={onConfirm}
      onCancel={onCancel}
    >
      <p>{t('integrations.setup.body', { provider: PROVIDER_NAME[plan.provider] })}</p>
      <p className="mono-text intg-dir">{plan.file}</p>
      {plan.added.length > 0 && (
        <p>{t('integrations.setup.added', { events: plan.added.join(', ') })}</p>
      )}
      {plan.updated.length > 0 && (
        <p>{t('integrations.setup.updated', { events: plan.updated.join(', ') })}</p>
      )}
      {plan.kind === 'installStatusLine' && <p>{t('integrations.limits.installBody')}</p>}
      {plan.kind === 'removeStatusLine' && <p>{t('integrations.limits.removeBody')}</p>}
      {plan.keepsOwnStatusLine && <p>{t(OWN_STATUS_LINE[plan.kind])}</p>}
      <p>{t(plan.keepsBackup ? 'integrations.setup.backup' : 'integrations.setup.newFile')}</p>
      {plan.providerReviewRequired && <p>{t('integrations.setup.codexReview')}</p>}
      <p>{t('integrations.setup.approvals')}</p>
    </ConfirmDialog>
  );
}

/**
 * Plan limits of Claude (KL-014G.3), from two sources. Asking the account covers every
 * conversation and belongs to the user's own approved configuration. The status line reports
 * from terminal sessions only; it stays available, and its removal needs no approval.
 */
function PlanLimits({
  candidate,
  approved,
  reading,
  disabled,
  run,
  onSetup,
}: {
  candidate: TrustCandidateView;
  approved: boolean;
  /** Whether Klauvie asks the Claude account. */
  reading: boolean;
  disabled: boolean;
  run: Run;
  onSetup: (kind: SetupKind) => void;
}) {
  const { t } = useI18n();
  const [asking, setAsking] = useState(false);
  const state = candidate.statusLine;
  const installed = state === 'installed' || state === 'outdated';
  const own = candidate.scope === 'user';
  const account = own && (approved || reading);
  // With the account as the source, the terminal adds nothing worth offering.
  const terminal = installed || (approved && !(own && reading));
  if (state === null || (!account && !terminal)) return null;
  return (
    <section className="intg-limits" aria-label={t('integrations.limits.title')}>
      {account && (
        <>
          <p className="intg-note">
            <b>{t('integrations.limits.title')}</b>{' '}
            {t(reading ? 'integrations.limits.accountOn' : 'integrations.limits.accountOff')}
          </p>
          <div className="intg-acts">
            {reading ? (
              <Button
                size="sm"
                variant="ghost"
                disabled={disabled}
                onClick={() => run(() => api.setClaudeLimits(false), 'toast.limitsOff')}
              >
                {t('integrations.limits.accountStop')}
              </Button>
            ) : (
              <Button size="sm" disabled={disabled} onClick={() => setAsking(true)}>
                {t('integrations.limits.accountStart')}
              </Button>
            )}
          </div>
        </>
      )}
      {asking && (
        <ConfirmDialog
          title={t('integrations.limits.accountTitle')}
          confirmLabel={t('integrations.limits.accountConfirm')}
          busy={disabled}
          onConfirm={() => {
            setAsking(false);
            run(() => api.setClaudeLimits(true), 'toast.limitsOn');
          }}
          onCancel={() => setAsking(false)}
        >
          <p>{t('integrations.limits.accountHow')}</p>
          <p>{t('integrations.limits.accountWhen')}</p>
          <p>{t('integrations.limits.accountExperimental')}</p>
        </ConfirmDialog>
      )}
      {terminal && (
        <TerminalLimits state={state} approved={approved} disabled={disabled} onSetup={onSetup} />
      )}
    </section>
  );
}

function TerminalLimits({
  state,
  approved,
  disabled,
  onSetup,
}: {
  state: StatusLine;
  approved: boolean;
  disabled: boolean;
  onSetup: (kind: SetupKind) => void;
}) {
  const { t } = useI18n();
  const installed = state === 'installed' || state === 'outdated';
  return (
    <>
      <p className="intg-note">
        <b>{t('integrations.limits.terminal')}</b> {t(`integrations.limits.${state}`)}
      </p>
      <div className="intg-acts">
        {approved && (state === 'notInstalled' || state === 'outdated') && (
          <Button
            size="sm"
            variant="ghost"
            disabled={disabled}
            onClick={() => onSetup('installStatusLine')}
          >
            {t(state === 'outdated' ? 'integrations.limits.repair' : 'integrations.limits.install')}
          </Button>
        )}
        {installed && (
          <Button
            size="sm"
            variant="ghost"
            disabled={disabled}
            onClick={() => onSetup('removeStatusLine')}
          >
            {t('integrations.limits.remove')}
          </Button>
        )}
      </div>
    </>
  );
}

/** Status line, actions, approval form and removal confirmation of one configuration. */
function EntryBody({
  entry,
  claudeLimits,
  busy,
  run,
  compact = false,
}: {
  entry: Entry;
  claudeLimits: boolean;
  busy: boolean;
  run: Run;
  compact?: boolean;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const [mode, setMode] = useState<'idle' | 'approve' | 'remove'>('idle');
  const [plan, setPlan] = useState<SetupPlanView | null>(null);
  const [planning, setPlanning] = useState(false);
  const ref: ConfigurationRef = {
    provider: entry.provider,
    configurationId: entry.configurationId,
  };
  const { candidate, record, state } = entry;
  const canApprove = candidate?.liveVerified ?? false;
  const canCheck = candidate !== null && candidate.health !== 'checking';
  const canSetUp = candidate?.health === 'needsRepair' || candidate?.health === 'disconnected';
  const reapproval = state === 'approvalNeeded' && record !== null;
  const events = eventsLine(t, entry);
  const addable = unselectedEvents(entry);

  const prepareSetup = (kind: SetupKind) => {
    setPlanning(true);
    api
      .planProviderSetup(ref, kind)
      .then(setPlan, (thrown: unknown) => show(errorMessage(i18n, toAppError(thrown))))
      .finally(() => setPlanning(false));
  };
  // A plan works once, so the dialog closes whether or not it could be applied.
  const confirmSetup = ({ planId, kind }: SetupPlanView) => {
    setPlan(null);
    run(() => api.applyProviderSetup(planId), SETUP_DONE[kind]);
  };
  const check = () => run(() => api.checkPanelTrust(ref));
  const approve = (surface: Surface, capabilities: Capability[]) =>
    run(
      () => api.approvePanelTrust({ ...ref, surface, capabilities }),
      'toast.approved',
      () => setMode('idle'),
    );
  const remove = () =>
    run(
      () => api.revokePanelTrust(ref),
      'toast.revoked',
      () => setMode('idle'),
    );

  return (
    <>
      <p className="intg-hint">
        {t(reapproval ? 'integrations.stateHint.reapproval' : `integrations.stateHint.${state}`)}
      </p>
      {EXPLAINED.has(state) && candidate && candidate.health !== 'notChecked' && (
        <p className="intg-hint intg-problem">
          <b>{t(`${HEALTH_KEY[candidate.health]}.label`)}</b>{' '}
          {t(`${HEALTH_KEY[candidate.health]}.hint`)}
        </p>
      )}
      {!compact && (
        <dl className="intg-facts">
          <div>
            <dt>{t('integrations.facts.surface')}</dt>
            <dd>{supportedSurfaces(i18n, entry)}</dd>
          </div>
          <div>
            <dt>{t(events.label)}</dt>
            <dd>{events.value}</dd>
          </div>
        </dl>
      )}
      {mode === 'idle' && addable.length > 0 && (
        <p className="intg-note">
          {t('integrations.addable', {
            events: addable.map((c) => capabilityLabel(t, c)).join(', '),
          })}
          {!canApprove && ` ${t('integrations.addableCheck')}`}
        </p>
      )}
      {mode === 'idle' && candidate?.timeLimitOutdated && (
        <p className="intg-note">{t('integrations.timeLimit')}</p>
      )}
      {mode === 'approve' && candidate && canApprove ? (
        <ApprovalForm
          candidate={candidate}
          current={state === 'connected' ? record : null}
          busy={busy}
          onApprove={approve}
          onCancel={() => setMode('idle')}
        />
      ) : mode === 'remove' && record ? (
        <div className="intg-confirm" role="group" aria-label={t('integrations.remove.group')}>
          <p>{t('integrations.remove.body')}</p>
          <div className="intg-acts">
            <Button size="sm" variant="primary" disabled={busy} onClick={remove}>
              {t('integrations.remove.confirm')}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setMode('idle')}>
              {t('integrations.cancel')}
            </Button>
          </div>
        </div>
      ) : (
        <div className="intg-acts">
          {canApprove && state === 'approvalNeeded' && (
            <Button size="sm" variant="primary" disabled={busy} onClick={() => setMode('approve')}>
              {t(reapproval ? 'integrations.action.reapprove' : 'integrations.action.connect')}
            </Button>
          )}
          {canApprove && addable.length > 0 && (
            <Button size="sm" variant="primary" disabled={busy} onClick={() => setMode('approve')}>
              {t('integrations.action.update')}
            </Button>
          )}
          {canSetUp && (
            <Button
              size="sm"
              variant="primary"
              disabled={busy || planning}
              onClick={() => prepareSetup('repairHooks')}
            >
              {t(
                candidate.health === 'needsRepair'
                  ? 'integrations.action.repair'
                  : 'integrations.action.addHook',
              )}
            </Button>
          )}
          {candidate?.timeLimitOutdated && (
            <Button
              size="sm"
              disabled={busy || planning}
              onClick={() => prepareSetup('repairHooks')}
            >
              {t('integrations.action.renewTimeLimit')}
            </Button>
          )}
          {canCheck && (state !== 'approvalNeeded' || reapproval) && (
            <Button size="sm" disabled={busy} onClick={check}>
              {candidate.health === 'notChecked'
                ? t('integrations.check')
                : t('integrations.recheck')}
            </Button>
          )}
          {candidate?.health === 'checking' && (
            <Button size="sm" disabled>
              {t('integrations.state.checking')}
            </Button>
          )}
          {record && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => setMode('remove')}>
              {t('integrations.remove.ask')}
            </Button>
          )}
        </div>
      )}
      {mode === 'idle' && candidate && (
        <PlanLimits
          candidate={candidate}
          approved={record?.validity === 'valid'}
          reading={claudeLimits}
          disabled={busy || planning}
          run={run}
          onSetup={prepareSetup}
        />
      )}
      {!compact && entry.provider === 'codex' && state !== 'connected' && (
        <p className="intg-note">{codexStepNote(t, entry)}</p>
      )}
      {plan && (
        <SetupDialog
          plan={plan}
          busy={busy}
          onConfirm={() => confirmSetup(plan)}
          onCancel={() => setPlan(null)}
        />
      )}
    </>
  );
}

/**
 * Codex asks for two separate approvals. Codex's own hook trust (its Hooks screen) decides
 * whether the hook runs at all; Klauvie's approval decides whether its events change state.
 * Neither grants the other, and Klauvie never edits Codex's trust.
 */
function codexStepNote(t: Translate, entry: Entry): string {
  if (entry.candidate?.health === 'verified' && !entry.record)
    return t('integrations.codex.step1Done');
  return t('integrations.codex.twoApprovals');
}

/** Paths, ids, check details, contract and approval dates: kept out of the main view. */
function Advanced({ entry }: { entry: Entry }) {
  const i18n = useI18n();
  const { t } = i18n;
  const { candidate, record } = entry;
  return (
    <details className="intg-more">
      <summary>{t('integrations.advanced')}</summary>
      <dl className="tech-list intg-tech">
        <div>
          <dt>{t('integrations.detail.directory')}</dt>
          <dd className="mono-text intg-dir">{entry.directory}</dd>
        </div>
        {entry.scope && (
          <div>
            <dt>{t('integrations.detail.scope')}</dt>
            <dd>{t(SCOPE_KEY[entry.scope])}</dd>
          </div>
        )}
        <div>
          <dt>{t('integrations.detail.id')}</dt>
          <dd className="mono-text">{entry.configurationId.slice(0, 12)}</dd>
        </div>
        <div>
          <dt>{t('integrations.detail.check')}</dt>
          <dd>
            {candidate
              ? `${t(`${HEALTH_KEY[candidate.health]}.label`)} ${t(`${HEALTH_KEY[candidate.health]}.hint`)}`
              : t('integrations.detail.notFound')}
          </dd>
        </div>
        {candidate && !candidate.liveVerified && entry.state === 'connected' && (
          <div>
            <dt>{t('integrations.detail.firstEvent')}</dt>
            <dd>{t('integrations.detail.firstEventBody')}</dd>
          </div>
        )}
        {record && (
          <>
            <div>
              <dt>{t('integrations.detail.approval')}</dt>
              <dd className="tnum">
                {t('integrations.detail.approvedAt', {
                  when: absolute(i18n, record.approvedAt),
                  version: record.contractVersion,
                })}
              </dd>
            </div>
            <div>
              <dt>{t('integrations.detail.selected')}</dt>
              <dd>
                {record.selected.map((c) => capabilityLabel(t, c)).join(', ') || t('common.none')}
              </dd>
            </div>
            {record.withdrawn.length > 0 && (
              <div>
                <dt>{t('integrations.detail.withdrawn')}</dt>
                <dd>
                  {t('integrations.detail.withdrawnBody', {
                    events: record.withdrawn.map((c) => capabilityLabel(t, c)).join(', '),
                  })}
                </dd>
              </div>
            )}
          </>
        )}
      </dl>
    </details>
  );
}

function OtherConfigurations({
  others,
  claudeLimits,
  busy,
  run,
}: {
  others: Entry[];
  claudeLimits: boolean;
  busy: boolean;
  run: Run;
}) {
  const { t } = useI18n();
  if (others.length === 0) return null;
  return (
    <details className="intg-more">
      <summary>
        {t('integrations.others')} <span className="sec-count tnum">{others.length}</span>
      </summary>
      <ul className="intg-others">
        {others.map((entry) => (
          <li key={entry.configurationId} className="intg-other">
            <div className="intg-other-head">
              <p className="intg-other-name">
                {entry.scope ? t(SCOPE_KEY[entry.scope]) : t('common.unknown')}
                <span className="mono-text intg-dir">{entry.directory}</span>
              </p>
              <StatePill state={entry.state} />
            </div>
            <EntryBody entry={entry} claudeLimits={claudeLimits} busy={busy} run={run} compact />
            <Advanced entry={entry} />
          </li>
        ))}
      </ul>
    </details>
  );
}

function ProviderCard({
  provider,
  state,
  main,
  others,
  claudeLimits,
  busy,
  run,
}: ProviderGroup & {
  claudeLimits: boolean;
  busy: boolean;
  run: Run;
}) {
  const { t } = useI18n();
  const titleId = useId();
  return (
    <article
      className="intg-card"
      aria-labelledby={titleId}
      aria-busy={state === 'checking' || undefined}
    >
      <header className="intg-head">
        <ProviderMark provider={provider} size={24} />
        <div className="intg-who">
          <h2 id={titleId} className="intg-title">
            {PROVIDER_NAME[provider]}
          </h2>
          {main?.scope && <p className="intg-sub">{t(SCOPE_KEY[main.scope])}</p>}
        </div>
        <StatePill state={state} />
      </header>
      {main ? (
        <>
          <EntryBody
            key={main.configurationId}
            entry={main}
            claudeLimits={claudeLimits}
            busy={busy}
            run={run}
          />
          <OtherConfigurations others={others} claudeLimits={claudeLimits} busy={busy} run={run} />
          <Advanced entry={main} />
        </>
      ) : (
        <p className="intg-hint">
          {t(state === 'undetermined' ? 'integrations.unreadable' : 'integrations.notFound', {
            provider: PROVIDER_NAME[provider],
          })}
        </p>
      )}
    </article>
  );
}

/**
 * Integrations (DECISIONS §11, DESKTOP.md "PanelTrust"): one card per provider. The user checks
 * a configuration, declares its surface and picks contract-allowed events. A missing or outdated
 * hook is repaired only after the dialog that names the file and the hooks was confirmed. Only
 * configuration ids and plan ids leave the UI, never paths.
 */
export function Integrations({ state }: { state: TrustState }) {
  const { trust, error, reload, apply } = state;
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const [busy, setBusy] = useState(false);

  const run: Run = (request, done, onSuccess) => {
    setBusy(true);
    void apply(request).then((failure) => {
      setBusy(false);
      if (failure) {
        show(errorMessage(i18n, failure));
        return;
      }
      if (done) show(t(done));
      onSuccess?.();
    });
  };

  if (!trust) {
    return error ? (
      <EmptyState
        title={t('integrations.loadFailed')}
        action={
          <Button size="sm" onClick={() => void reload()}>
            {t('common.retry')}
          </Button>
        }
      >
        {errorMessage(i18n, error)}
      </EmptyState>
    ) : null;
  }

  return (
    <div className="intg">
      <p className="intg-lead">{t('integrations.lead')}</p>
      {trust.loadFailed && (
        <p className="intg-warn" role="alert">
          <Icon icon={CircleAlert} size={16} className="intg-pill-icon text-warning" />
          <span>
            <b>{t('integrations.trustLoadFailed.title')}</b>{' '}
            {t('integrations.trustLoadFailed.body')}
          </span>
        </p>
      )}
      <ul className="intg-providers">
        {providerGroups(trust).map((group) => (
          <li key={group.provider}>
            <ProviderCard {...group} claudeLimits={trust.claudeLimits} busy={busy} run={run} />
          </li>
        ))}
      </ul>
    </div>
  );
}
