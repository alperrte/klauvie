import { Bell } from 'lucide-react';

import { useI18n } from '../../i18n';
import { IconButton } from '../ui';

export interface NotificationBellProps {
  /** Unread notifications of every provider, from the dashboard's counts. */
  unread: number | null;
  /** The history drawer is open. */
  open: boolean;
  onToggle: () => void;
}

/**
 * Opens the notification history (KL-011 centre) as a drawer on the Sessions screen. The count is
 * also in the accessible name, so colour and the badge are never the only carrier.
 */
export function NotificationBell({ unread, open, onToggle }: NotificationBellProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const count = unread ?? 0;
  const name = t('nav.notifications');
  return (
    <span className="bell">
      <IconButton
        icon={Bell}
        label={count > 0 ? `${name}, ${t('nav.unread', { count })}` : name}
        aria-expanded={open}
        onClick={onToggle}
      />
      {count > 0 && (
        <span className="bell-count tnum" aria-hidden="true">
          {i18n.number(count)}
        </span>
      )}
    </span>
  );
}
