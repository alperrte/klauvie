import { useState } from 'react';

import { api } from '../../api/client';
import type {
  AccountLimits as AccountState,
  LimitSource,
  SetupKind,
  TrustCandidateView,
} from '../../api/types';
import { useI18n } from '../../i18n';
import { Button, ConfirmDialog } from '../ui';
import type { Entry } from './connection';
import { Row } from './Row';
import type { TrustRun } from './useTrustRun';

interface LimitSources {
  /** Klauvie may ask, or already asks, the Claude account. */
  account: boolean;
  /** Klauvie's plugin in Claude Code; null when there is nothing to offer or to undo. */
  plugin: LimitSource | null;
  /** The status line of terminal sessions; null in the same cases. */
  terminal: LimitSource | null;
}

const isInstalled = (state: LimitSource | null) => state === 'installed' || state === 'outdated';

/** Whether this configuration reports plan limits to Klauvie by itself. */
export const reportsLimits = ({ statusLine, limitsPlugin }: TrustCandidateView) =>
  isInstalled(statusLine) || isInstalled(limitsPlugin);

/**
 * Plan limits of Claude have three sources. Klauvie's plugin (KL-018.1) gets them from Claude
 * Code after each answer, in VS Code and in the terminal. The status line reports from terminal
 * sessions only. Asking the account (KL-014G.3) is possible in a personal build alone. Removing
 * a source needs no approval.
 */
export function limitSources(
  candidate: TrustCandidateView,
  approved: boolean,
  asking: AccountState,
): LimitSources {
  const { statusLine, limitsPlugin, scope } = candidate;
  if (statusLine === null) return { account: false, plugin: null, terminal: null };
  const own = scope === 'user' && asking !== 'unavailable';
  const reading = asking === 'on';
  // With the account as the source, the others add nothing worth offering.
  const offered = (source: LimitSource | null) =>
    isInstalled(source) || (approved && !(own && reading)) ? source : null;
  return {
    account: own && (approved || reading),
    plugin: offered(limitsPlugin),
    terminal: offered(statusLine),
  };
}

export const isApproved = ({ record }: Entry) => record?.validity === 'valid';

/** Asking the Claude account: off until the user turned it on in the dialog. */
export function AccountLimits({
  reading,
  disabled,
  run,
}: {
  reading: boolean;
  disabled: boolean;
  run: TrustRun['run'];
}) {
  const { t } = useI18n();
  const [asking, setAsking] = useState(false);
  return (
    <>
      <Row
        title={t('integrations.limits.account')}
        action={
          reading ? (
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
          )
        }
      >
        <p>{t(reading ? 'integrations.limits.accountOn' : 'integrations.limits.accountOff')}</p>
      </Row>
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
    </>
  );
}

interface SourceProps {
  state: LimitSource;
  approved: boolean;
  disabled: boolean;
  onSetup: (kind: SetupKind) => void;
}

export function PluginLimits({ state, approved, disabled, onSetup }: SourceProps) {
  const { t } = useI18n();
  return (
    <Row
      title={t('integrations.limits.plugin')}
      tag={t('common.experimental')}
      action={
        <>
          {approved && (state === 'notInstalled' || state === 'outdated') && (
            <Button size="sm" disabled={disabled} onClick={() => onSetup('installLimitsPlugin')}>
              {t(
                state === 'outdated'
                  ? 'integrations.limits.pluginRenew'
                  : 'integrations.limits.pluginInstall',
              )}
            </Button>
          )}
          {isInstalled(state) && (
            <Button
              size="sm"
              variant="ghost"
              disabled={disabled}
              onClick={() => onSetup('removeLimitsPlugin')}
            >
              {t('integrations.limits.pluginRemove')}
            </Button>
          )}
        </>
      }
    >
      <p>{t(`integrations.limits.plugin.${state}`)}</p>
    </Row>
  );
}

export function TerminalLimits({ state, approved, disabled, onSetup }: SourceProps) {
  const { t } = useI18n();
  return (
    <Row
      title={t('integrations.limits.terminal')}
      action={
        <>
          {approved && (state === 'notInstalled' || state === 'outdated') && (
            <Button size="sm" disabled={disabled} onClick={() => onSetup('installStatusLine')}>
              {t(
                state === 'outdated' ? 'integrations.limits.repair' : 'integrations.limits.install',
              )}
            </Button>
          )}
          {isInstalled(state) && (
            <Button
              size="sm"
              variant="ghost"
              disabled={disabled}
              onClick={() => onSetup('removeStatusLine')}
            >
              {t('integrations.limits.remove')}
            </Button>
          )}
        </>
      }
    >
      <p>{t(`integrations.limits.${state}`)}</p>
    </Row>
  );
}
