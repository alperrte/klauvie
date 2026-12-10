import { OctagonAlert } from 'lucide-react';

import { Button, Icon, InfoText, useDisclosure } from '../ui';
import { STARTUP_FAILURE } from './health';

export interface StartupFailedProps {
  onRetry: () => void;
  busy: boolean;
  /** Technical kind, shown only under [Ayrıntılar]. */
  detail: string;
}

/** Full page when startup failed and there is no data (§9.2, row 1). */
export function StartupFailed({ onRetry, busy, detail }: StartupFailedProps) {
  const { triggerProps, panelProps } = useDisclosure();
  return (
    <div className="startup-failed">
      <Icon icon={OctagonAlert} size={28} className="text-error" />
      <h2 className="startup-title">{STARTUP_FAILURE.title}</h2>
      <p className="startup-body">{STARTUP_FAILURE.body}</p>
      <div className="flex gap-2">
        <Button variant="primary" disabled={busy} onClick={onRetry}>
          Yeniden dene
        </Button>
        <Button variant="ghost" {...triggerProps}>
          Ayrıntılar
        </Button>
      </div>
      <InfoText {...panelProps}>
        <span className="mono-text">{detail}</span>
      </InfoText>
    </div>
  );
}
