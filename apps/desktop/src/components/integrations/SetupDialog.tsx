import type { SetupKind, SetupPlanView } from '../../api/types';
import { useI18n, type MessageKey } from '../../i18n';
import { ConfirmDialog, Disclosure, PROVIDER_NAME } from '../ui';

const TITLE = {
  repairHooks: 'integrations.setup.title',
  removeHooks: 'integrations.remove.group',
  installStatusLine: 'integrations.limits.installTitle',
  removeStatusLine: 'integrations.limits.removeTitle',
  installLimitsPlugin: 'integrations.limits.pluginInstallTitle',
  removeLimitsPlugin: 'integrations.limits.pluginRemoveTitle',
} as const satisfies Record<SetupKind, MessageKey>;

const CONFIRM = {
  repairHooks: 'integrations.setup.confirm',
  removeHooks: 'integrations.remove.confirm',
  installStatusLine: 'integrations.setup.confirm',
  removeStatusLine: 'integrations.setup.confirm',
  installLimitsPlugin: 'integrations.limits.pluginConfirm',
  removeLimitsPlugin: 'integrations.limits.pluginRemoveConfirm',
} as const satisfies Record<SetupKind, MessageKey>;

const BODY = {
  repairHooks: 'integrations.setup.body',
  removeHooks: 'integrations.setup.removeBody',
  installStatusLine: 'integrations.limits.installBody',
  removeStatusLine: 'integrations.limits.removeBody',
  installLimitsPlugin: 'integrations.limits.pluginHow',
  removeLimitsPlugin: 'integrations.limits.pluginRemoveBody',
} as const satisfies Record<SetupKind, MessageKey>;

/** The plugin is a folder of Klauvie's own, so nothing of the user's is changed or backed up. */
const PLUGIN_NOTES = {
  installLimitsPlugin: [
    'integrations.limits.pluginPrivacy',
    'integrations.limits.pluginWhen',
    'integrations.limits.pluginExperimental',
  ],
  removeLimitsPlugin: ['integrations.limits.pluginRemoveWhen'],
} as const satisfies Partial<Record<SetupKind, readonly MessageKey[]>>;

const isPlugin = (kind: SetupKind): kind is keyof typeof PLUGIN_NOTES => kind in PLUGIN_NOTES;

interface SetupDialogProps {
  plan: SetupPlanView;
  busy: boolean;
  /** The configuration also reports plan limits to Klauvie, which this change leaves alone. */
  limitsStay?: boolean;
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
  limitsStay = false,
  onConfirm,
  onCancel,
}: SetupDialogProps) {
  const { t } = useI18n();
  const removal = plan.kind === 'removeHooks';
  const notes = isPlugin(plan.kind) ? PLUGIN_NOTES[plan.kind] : null;
  const events = [
    ['integrations.setup.added', plan.added],
    ['integrations.setup.updated', plan.updated],
    ['integrations.setup.removed', plan.removed],
  ] as const;
  return (
    <ConfirmDialog
      title={t(TITLE[plan.kind])}
      confirmLabel={t(CONFIRM[plan.kind])}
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
      {removal && limitsStay && <p>{t('integrations.setup.limitsStay')}</p>}
      {notes?.map((key) => (
        <p key={key}>{t(key)}</p>
      ))}
      {!notes && (
        <p>{t(plan.keepsBackup ? 'integrations.setup.backup' : 'integrations.setup.newFile')}</p>
      )}
      {plan.providerReviewRequired && <p>{t('integrations.setup.codexReview')}</p>}
      {!removal && !notes && <p>{t('integrations.setup.approvals')}</p>}
      <Disclosure summary={t('integrations.setup.technical')}>
        <p className="mono-text intg-dir">{plan.file}</p>
        {events.map(([key, names]) =>
          names.length > 0 ? <p key={key}>{t(key, { events: names.join(', ') })}</p> : null,
        )}
      </Disclosure>
    </ConfirmDialog>
  );
}
