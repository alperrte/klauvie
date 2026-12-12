import { useId, useState, type FormEvent } from 'react';
import {
  CircleAlert,
  CircleCheck,
  CircleDashed,
  CircleHelp,
  LoaderCircle,
  ShieldCheck,
  Unplug,
  Wrench,
  type LucideIcon,
} from 'lucide-react';

import { api, errorMessage } from '../../api/client';
import type {
  Capability,
  ConnectionHealth,
  Scope,
  Surface,
  TrustCandidateView,
  TrustRecordView,
  TrustValidity,
  TrustView,
} from '../../api/types';
import { useI18n, type MessageKey, type Translate } from '../../i18n';
import { cn } from '../../lib/cn';
import { absolute } from '../../lib/time';
import { Button, EmptyState, Icon, PROVIDER_NAME, ProviderMark, useToast } from '../ui';
import { surfaceLabel } from '../dashboard/actions';
import type { TrustState } from './useTrust';

const CAPABILITY_KEY = {
  stop: 'capability.stop',
  claudeWrite: 'capability.claudeWrite',
  claudePermissionRequest: 'capability.claudePermissionRequest',
  claudeAskUserQuestion: 'capability.claudeAskUserQuestion',
  codexRequestUserInput: 'capability.codexRequestUserInput',
} as const satisfies Record<Capability, MessageKey>;

export function capabilityLabel(t: Translate, capability: Capability): string {
  return t(CAPABILITY_KEY[capability]);
}

const SCOPE_KEY = {
  user: 'integrations.scope.user',
  project: 'integrations.scope.project',
} as const satisfies Record<Scope, MessageKey>;

interface HealthSpec {
  key:
    | 'notChecked'
    | 'checking'
    | 'configured'
    | 'verified'
    | 'needsRepair'
    | 'unknown'
    | 'disconnected';
  icon: LucideIcon;
  tone: string;
}

/** Connection check results (DESKTOP.md "PanelTrust"). A check never grants trust. */
export const HEALTH: Record<ConnectionHealth, HealthSpec> = {
  notChecked: { key: 'notChecked', icon: CircleDashed, tone: 'text-ink-muted' },
  checking: { key: 'checking', icon: LoaderCircle, tone: 'text-active' },
  configured: { key: 'configured', icon: CircleHelp, tone: 'text-warning' },
  verified: { key: 'verified', icon: CircleCheck, tone: 'text-active' },
  needsRepair: { key: 'needsRepair', icon: Wrench, tone: 'text-error' },
  unknown: { key: 'unknown', icon: CircleAlert, tone: 'text-warning' },
  disconnected: { key: 'disconnected', icon: Unplug, tone: 'text-ink-muted' },
};

const VALIDITY_KEY = {
  valid: null,
  needsReapproval: 'integrations.validity.needsReapproval',
  unreadable: 'integrations.validity.unreadable',
} as const satisfies Record<TrustValidity, MessageKey | null>;

function ApprovalForm({
  candidate,
  busy,
  onApprove,
}: {
  candidate: TrustCandidateView;
  busy: boolean;
  onApprove: (surface: Surface, capabilities: Capability[]) => void;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const id = useId();
  const [surface, setSurface] = useState<Surface | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<Capability>>(new Set());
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
    setChosen(new Set()); // Nothing is preselected, also after a surface change.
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
      <Button type="submit" size="sm" variant="primary" disabled={!ready}>
        {candidate.trusted ? t('integrations.form.update') : t('integrations.form.approve')}
      </Button>
    </form>
  );
}

function CandidateCard({
  candidate,
  busy,
  onCheck,
  onApprove,
}: {
  candidate: TrustCandidateView;
  busy: boolean;
  onCheck: () => void;
  onApprove: (surface: Surface, capabilities: Capability[]) => void;
}) {
  const { t } = useI18n();
  const titleId = useId();
  const health = HEALTH[candidate.health];
  const checking = candidate.health === 'checking';
  return (
    <article className="intg-card" aria-labelledby={titleId} aria-busy={checking || undefined}>
      <div className="intg-head">
        <ProviderMark provider={candidate.provider} size={24} />
        <div className="intg-who">
          <h3 id={titleId} className="intg-title">
            {PROVIDER_NAME[candidate.provider]} · {t(SCOPE_KEY[candidate.scope])}
          </h3>
          <p className="intg-dir mono-text">{candidate.directory}</p>
        </div>
        {candidate.trusted && (
          <span className="intg-badge">
            <Icon icon={ShieldCheck} size={15} />
            {t('integrations.approved')}
          </span>
        )}
      </div>
      <p className="intg-health">
        <Icon icon={health.icon} size={16} className={cn('intg-health-icon', health.tone)} />
        <span>
          <b>{t(`integrations.health.${health.key}.label`)}</b>{' '}
          {t(`integrations.health.${health.key}.hint`)}
        </span>
      </p>
      <div className="intg-acts">
        <Button size="sm" disabled={checking || busy} onClick={onCheck}>
          {candidate.health === 'notChecked' ? t('integrations.check') : t('integrations.recheck')}
        </Button>
      </div>
      {candidate.provider === 'codex' && <p className="intg-note">{codexStepNote(t, candidate)}</p>}
      {candidate.health === 'verified' && (
        <ApprovalForm candidate={candidate} busy={busy} onApprove={onApprove} />
      )}
    </article>
  );
}

/**
 * Codex asks for two separate approvals. Codex's own hook trust (its Hooks screen) decides
 * whether the hook runs at all; Klauvie's approval decides whether its events change state.
 * Neither grants the other, and Klauvie never edits Codex's trust.
 */
function codexStepNote(t: Translate, candidate: TrustCandidateView): string {
  if (candidate.health === 'verified' && !candidate.trusted)
    return t('integrations.codex.step1Done');
  if (candidate.health === 'verified') return t('integrations.codex.bothDone');
  return t('integrations.codex.twoApprovals');
}

function RecordCard({
  record,
  busy,
  onRevoke,
}: {
  record: TrustRecordView;
  busy: boolean;
  onRevoke: () => void;
}) {
  const i18n = useI18n();
  const { t } = i18n;
  const titleId = useId();
  const [confirming, setConfirming] = useState(false);
  const problemKey = VALIDITY_KEY[record.validity];
  return (
    <article className="intg-card" aria-labelledby={titleId}>
      <div className="intg-head">
        <ProviderMark provider={record.provider} size={24} />
        <div className="intg-who">
          <h3 id={titleId} className="intg-title">
            {PROVIDER_NAME[record.provider]}
            {record.scope && ` · ${t(SCOPE_KEY[record.scope])}`}
          </h3>
          <p className="intg-dir mono-text">{record.directory}</p>
        </div>
      </div>
      {problemKey && (
        <p className="intg-health">
          <Icon icon={CircleAlert} size={16} className="intg-health-icon text-warning" />
          <span>{t(problemKey)}</span>
        </p>
      )}
      <dl className="tech-list intg-facts">
        <div>
          <dt>{t('integrations.record.surface')}</dt>
          <dd>
            {record.surface
              ? t('integrations.record.declared', { surface: surfaceLabel(i18n, record.surface) })
              : t('common.unknown')}
          </dd>
        </div>
        <div>
          <dt>{t('integrations.record.selected')}</dt>
          <dd>
            {record.selected.map((c) => capabilityLabel(t, c)).join(', ') || t('common.none')}
          </dd>
        </div>
        {record.withdrawn.length > 0 && (
          <div>
            <dt>{t('integrations.record.withdrawn')}</dt>
            <dd>
              {t('integrations.record.withdrawnBody', {
                events: record.withdrawn.map((c) => capabilityLabel(t, c)).join(', '),
              })}
            </dd>
          </div>
        )}
        <div>
          <dt>{t('integrations.record.approval')}</dt>
          <dd className="tnum">
            {t('integrations.record.approvedAt', {
              when: absolute(i18n, record.approvedAt),
              version: record.contractVersion,
            })}
          </dd>
        </div>
      </dl>
      {confirming ? (
        <div
          className="intg-confirm"
          role="group"
          aria-label={t('integrations.record.revokeGroup')}
        >
          <p>{t('integrations.record.revokeBody')}</p>
          <div className="intg-acts">
            <Button size="sm" variant="primary" disabled={busy} onClick={onRevoke}>
              {t('integrations.record.revoke')}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setConfirming(false)}>
              {t('integrations.record.cancel')}
            </Button>
          </div>
        </div>
      ) : (
        <div className="intg-acts">
          <Button size="sm" disabled={busy} onClick={() => setConfirming(true)}>
            {t('integrations.record.revokeAsk')}
          </Button>
        </div>
      )}
    </article>
  );
}

/**
 * Minimal panel trust screen (DECISIONS §11, DESKTOP.md "PanelTrust"). The user checks a
 * configuration, declares its surface and picks contract-allowed events. It never installs,
 * repairs or edits hooks; only configuration ids leave the UI, never paths.
 */
export function Integrations({ state }: { state: TrustState }) {
  const { trust, error, reload, apply } = state;
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const [busy, setBusy] = useState(false);
  const candidatesId = useId();
  const recordsId = useId();

  const run = async (
    request: () => Promise<TrustView>,
    done?: 'toast.approved' | 'toast.revoked',
  ) => {
    setBusy(true);
    const failure = await apply(request);
    setBusy(false);
    if (failure) show(errorMessage(i18n, failure));
    else if (done) show(t(done));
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
        <p className="intg-health intg-warn" role="alert">
          <Icon icon={CircleAlert} size={16} className="intg-health-icon text-warning" />
          <span>
            <b>{t('integrations.trustLoadFailed.title')}</b>{' '}
            {t('integrations.trustLoadFailed.body')}
          </span>
        </p>
      )}

      <section aria-labelledby={candidatesId} className="sec">
        <h2 id={candidatesId} className="sec-head">
          {t('integrations.found')}
          <span className="sec-count tnum">{trust.candidates.length}</span>
        </h2>
        {trust.candidates.length === 0 ? (
          <p className="sec-line">{t('integrations.foundNone')}</p>
        ) : (
          <ul className="list">
            {trust.candidates.map((candidate) => {
              const ref = {
                provider: candidate.provider,
                configurationId: candidate.configurationId,
              };
              return (
                <li key={`${candidate.provider}:${candidate.configurationId}`}>
                  <CandidateCard
                    candidate={candidate}
                    busy={busy}
                    onCheck={() => void run(() => api.checkPanelTrust(ref))}
                    onApprove={(surface, capabilities) =>
                      void run(
                        () => api.approvePanelTrust({ ...ref, surface, capabilities }),
                        'toast.approved',
                      )
                    }
                  />
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <section aria-labelledby={recordsId} className="sec">
        <h2 id={recordsId} className="sec-head">
          {t('integrations.approvedHeading')}
          <span className="sec-count tnum">{trust.records.length}</span>
        </h2>
        {trust.records.length === 0 ? (
          <p className="sec-line">{t('integrations.approvedNone')}</p>
        ) : (
          <ul className="list">
            {trust.records.map((record) => (
              <li key={`${record.provider}:${record.configurationId}`}>
                <RecordCard
                  record={record}
                  busy={busy}
                  onRevoke={() =>
                    void run(
                      () =>
                        api.revokePanelTrust({
                          provider: record.provider,
                          configurationId: record.configurationId,
                        }),
                      'toast.revoked',
                    )
                  }
                />
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
