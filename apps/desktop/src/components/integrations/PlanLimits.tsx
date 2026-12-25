import { useState } from 'react';

import { api } from '../../api/client';
import type {
  AccountLimits as AccountState,
  SetupKind,
  StatusLine,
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
  /** The status line of terminal sessions; null when there is nothing to offer or to undo. */
  terminal: StatusLine | null;
}

/**
 * Plan limits of Claude (KL-014G.3) have two sources. Asking the account covers every
 * conversation and belongs to the user's own approved configuration, but only a personal build
 * can do it. The status line reports
 * from terminal sessions only; it stays available, and its removal needs no approval.
 */
export function limitSources(
  candidate: TrustCandidateView,
  approved: boolean,
  asking: AccountState,
): LimitSources {
  const { statusLine, scope } = candidate;
  if (statusLine === null) return { account: false, terminal: null };
  const own = scope === 'user' && asking !== 'unavailable';
  const reading = asking === 'on';
  const installed = statusLine === 'installed' || statusLine === 'outdated';
  // With the account as the source, the terminal adds nothing worth offering.
  const offered = installed || (approved && !(own && reading));
  return { account: own && (approved || reading), terminal: offered ? statusLine : null };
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
        title={t('integrations.limits.title')}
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

export function TerminalLimits({
  state,
  approved,
  only,
  disabled,
  onSetup,
}: {
  state: StatusLine;
  approved: boolean;
  /** The terminal is the only source of this build. */
  only: boolean;
  disabled: boolean;
  onSetup: (kind: SetupKind) => void;
}) {
  const { t } = useI18n();
  const installed = state === 'installed' || state === 'outdated';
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
        </>
      }
    >
      <p>{t(`integrations.limits.${state}`)}</p>
      {only && <p>{t('integrations.limits.noPanel')}</p>}
    </Row>
  );
}
