import { OctagonAlert } from 'lucide-react';

import { useI18n } from '../../i18n';
import { Button, Icon, InfoText, useDisclosure } from '../ui';
import { startupFailure } from './health';

export interface StartupFailedProps {
  onRetry: () => void;
  busy: boolean;
  /** Technical kind, shown only under [Details]. */
  detail: string;
}

/** Full page when startup failed and there is no data (§9.2, row 1). */
export function StartupFailed({ onRetry, busy, detail }: StartupFailedProps) {
  const { t } = useI18n();
  const failure = startupFailure(t);
  const { triggerProps, panelProps } = useDisclosure();
  return (
    <div className="startup-failed">
      <Icon icon={OctagonAlert} size={28} className="text-error" />
      <h2 className="startup-title">{failure.title}</h2>
      <p className="startup-body">{failure.body}</p>
      <div className="flex gap-2">
        <Button variant="primary" disabled={busy} onClick={onRetry}>
          {t('common.retry')}
        </Button>
        <Button variant="ghost" {...triggerProps}>
          {t('common.details')}
        </Button>
      </div>
      <InfoText {...panelProps}>
        <span className="mono-text">{detail}</span>
      </InfoText>
    </div>
  );
}
