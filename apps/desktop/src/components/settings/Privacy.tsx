import { Trash2 } from 'lucide-react';
import { useId, useState } from 'react';

import { useI18n } from '../../i18n';
import { ClearHistoryDialog } from '../history/ClearHistoryDialog';
import { useForget } from '../history/useForget';
import { Button } from '../ui';
import { RetentionField } from './RetentionField';

/** The same permanent delete as on the history screen, with the same question before it. */
function ClearHistoryField() {
  const { t } = useI18n();
  const hintId = useId();
  const { busy, forget } = useForget();
  const [confirming, setConfirming] = useState(false);
  return (
    <div className="vset-group settings-action">
      <h3 className="vset-legend">{t('settings.clear.title')}</h3>
      <p id={hintId} className="vset-hint">
        {t('settings.clear.hint')}
      </p>
      <Button
        icon={Trash2}
        disabled={busy}
        aria-describedby={hintId}
        onClick={() => setConfirming(true)}
      >
        {t('history.clearAll')}
      </Button>
      {confirming && (
        <ClearHistoryDialog
          busy={busy}
          onConfirm={() => void forget({ kind: 'history' }).finally(() => setConfirming(false))}
          onCancel={() => setConfirming(false)}
        />
      )}
    </div>
  );
}

/** What Klauvie keeps (DECISIONS "Retention and privacy"), for how long, and how to delete it. */
export function Privacy() {
  const { t } = useI18n();
  return (
    <div className="settings-group vset">
      <div className="vset-group settings-facts">
        <h3 className="vset-legend">{t('settings.kept.title')}</h3>
        <p>{t('settings.kept.yes')}</p>
        <p>{t('settings.kept.no')}</p>
        <p>{t('settings.kept.where')}</p>
      </div>
      <RetentionField />
      <ClearHistoryField />
    </div>
  );
}
