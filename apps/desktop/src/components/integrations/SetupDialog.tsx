import type { SetupKind, SetupPlanView } from '../../api/types';
import { useI18n, type MessageKey } from '../../i18n';
import { ConfirmDialog, Disclosure, PROVIDER_NAME } from '../ui';

const TITLE = {
  repairHooks: 'integrations.setup.title',
  removeHooks: 'integrations.remove.group',
  installStatusLine: 'integrations.limits.installTitle',
  removeStatusLine: 'integrations.limits.removeTitle',
} as const satisfies Record<SetupKind, MessageKey>;

const BODY = {
  repairHooks: 'integrations.setup.body',
  removeHooks: 'integrations.setup.removeBody',
  installStatusLine: 'integrations.limits.installBody',
  removeStatusLine: 'integrations.limits.removeBody',
} as const satisfies Record<SetupKind, MessageKey>;

interface SetupDialogProps {
  plan: SetupPlanView;
  busy: boolean;
  /** The configuration also has Klauvie's status line, which this change leaves alone. */
  statusLineStays?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/**
 * Says in plain words what one prepared change does; the file and the hook names are a click
 * away. Confirming applies exactly this plan.
 */
export function SetupDialog({
  plan,
  busy,
  statusLineStays = false,
  onConfirm,
  onCancel,
}: SetupDialogProps) {
  const { t } = useI18n();
  const removal = plan.kind === 'removeHooks';
  const events = [
    ['integrations.setup.added', plan.added],
    ['integrations.setup.updated', plan.updated],
    ['integrations.setup.removed', plan.removed],
  ] as const;
  return (
    <ConfirmDialog
      title={t(TITLE[plan.kind])}
      confirmLabel={t(removal ? 'integrations.remove.confirm' : 'integrations.setup.confirm')}
      busy={busy}
      onConfirm={onConfirm}
      onCancel={onCancel}
    >
      <p>{t(BODY[plan.kind], { provider: PROVIDER_NAME[plan.provider] })}</p>
      {plan.keepsOwnStatusLine && (
        <p>
          {t(
            plan.kind === 'removeStatusLine'
              ? 'integrations.limits.ownRestored'
              : 'integrations.limits.ownKept',
          )}
        </p>
      )}
      {removal && statusLineStays && <p>{t('integrations.setup.statusLineStays')}</p>}
      <p>{t(plan.keepsBackup ? 'integrations.setup.backup' : 'integrations.setup.newFile')}</p>
      {plan.providerReviewRequired && <p>{t('integrations.setup.codexReview')}</p>}
      {!removal && <p>{t('integrations.setup.approvals')}</p>}
      <Disclosure summary={t('integrations.setup.technical')}>
        <p className="mono-text intg-dir">{plan.file}</p>
        {events.map(([key, names]) =>
          names.length > 0 ? <p key={key}>{t(key, { events: names.join(', ') })}</p> : null,
        )}
      </Disclosure>
    </ConfirmDialog>
  );
}
