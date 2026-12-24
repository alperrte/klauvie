import type { EditorId } from '../../api/types';
import { useI18n } from '../../i18n';
import { ConfirmDialog, Disclosure } from '../ui';
import { isOutdated, type BridgeSetup } from './useBridgeSetup';

const EDITOR_NAME: Record<EditorId, string> = {
  stable: 'Visual Studio Code',
  insiders: 'Visual Studio Code Insiders',
};

/** Says what the extension is for, where it goes and where it comes from. Nothing runs before. */
export function BridgeDialog({ setup }: { setup: BridgeSetup }) {
  const { t } = useI18n();
  const { asked, busy, confirm, cancel } = setup;
  if (!asked) return null;
  const update = asked.some(isOutdated);
  const confirmKey = update ? 'bridge.setup.updateConfirm' : 'bridge.setup.confirm';
  const editors = asked.map(({ editor }) => EDITOR_NAME[editor]).join(', ');
  return (
    <ConfirmDialog
      title={t(update ? 'bridge.setup.updateTitle' : 'bridge.setup.title')}
      confirmLabel={t(busy ? 'bridge.setup.busy' : confirmKey)}
      busy={busy}
      onConfirm={confirm}
      onCancel={cancel}
    >
      <p>{t('bridge.setup.body')}</p>
      <p>{t('bridge.setup.where', { editors })}</p>
      <p>{t('bridge.setup.source')}</p>
      <p>{t(update ? 'bridge.setup.reloadUpdate' : 'bridge.setup.reload')}</p>
      <Disclosure summary={t('integrations.setup.technical')}>
        <p>{t('bridge.setup.technical')}</p>
      </Disclosure>
    </ConfirmDialog>
  );
}
