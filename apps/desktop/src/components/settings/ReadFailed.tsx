import { useI18n } from '../../i18n';
import { Button } from '../ui';

/** A setting could not be read: says which one and tries again. */
export function ReadFailed({ text, onRetry }: { text: string; onRetry: () => void }) {
  const { t } = useI18n();
  return (
    <p className="vset-hint settings-failed" role="alert">
      {text}{' '}
      <Button size="sm" variant="ghost" onClick={onRetry}>
        {t('common.retry')}
      </Button>
    </p>
  );
}
