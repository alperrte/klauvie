import { useI18n } from '../../i18n';
import { ConfirmDialog } from '../ui';

interface ClearHistoryDialogProps {
  busy: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/** Asks before every finished session is deleted, from the history screen or from Settings. */
export function ClearHistoryDialog(props: ClearHistoryDialogProps) {
  const { t } = useI18n();
  return (
    <ConfirmDialog
      title={t('history.confirmAll.title')}
      confirmLabel={t('history.clearAll')}
      destructive
      {...props}
    >
      {t('history.confirmAll.body')}
    </ConfirmDialog>
  );
}
