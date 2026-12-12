import { FlaskConical } from 'lucide-react';

import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import { STATUS, TONE_CLASS, statusLabel, type StatusKind } from '../../lib/status';
import { Icon } from './Icon';

export interface StatusIconProps {
  kind: StatusKind;
  /** `LastKnown` freshness: the icon sits in a dashed ring. */
  lastKnown?: boolean;
  /** An unread notification exists for this session. */
  unread?: boolean;
  size?: number;
}

export function StatusIcon({
  kind,
  lastKnown = false,
  unread = false,
  size = 17,
}: StatusIconProps) {
  const spec = STATUS[kind];
  return (
    <span className={cn('status-icon', TONE_CLASS[spec.tone], lastKnown && 'status-icon-ring')}>
      <Icon icon={spec.icon} size={lastKnown ? 13 : size} />
      {unread && <span className="status-unread" aria-hidden="true" />}
    </span>
  );
}

export interface StatusTagProps extends StatusIconProps {
  activityCategory?: string;
  className?: string;
}

/** Status icon plus its label. Colour is never the only carrier: icon and text always appear. */
export function StatusTag({ activityCategory, className, ...icon }: StatusTagProps) {
  const i18n = useI18n();
  const spec = STATUS[icon.kind];
  return (
    <span className={cn('status-tag', TONE_CLASS[spec.tone], className)}>
      <StatusIcon {...icon} />
      <span>{statusLabel(i18n, icon.kind, activityCategory)}</span>
      {icon.lastKnown && <span className="sr-only">{i18n.t('status.srLastKnown')}</span>}
      {icon.unread && <span className="sr-only">{i18n.t('status.srUnread')}</span>}
    </span>
  );
}

/** Marks simulated or unverified signals (DASHBOARD §15). */
export function DemoTag({ className }: { className?: string }) {
  const { t } = useI18n();
  return (
    <span className={cn('demo-tag', className)}>
      <Icon icon={FlaskConical} size={12} />
      {t('common.demo')}
    </span>
  );
}
