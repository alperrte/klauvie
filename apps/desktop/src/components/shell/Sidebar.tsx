import { Inbox, LayoutList, Plug, type LucideIcon } from 'lucide-react';

import { useI18n } from '../../i18n';
import { BrandMark, Icon } from '../ui';

export type ShellView = 'sessions' | 'notifications' | 'integrations';

interface NavItem {
  value: ShellView;
  labelKey: 'nav.sessions' | 'nav.notifications' | 'nav.integrations';
  icon: LucideIcon;
}

// Settings joins when its screen is approved.
const NAV: readonly NavItem[] = [
  { value: 'sessions', labelKey: 'nav.sessions', icon: LayoutList },
  { value: 'notifications', labelKey: 'nav.notifications', icon: Inbox },
  { value: 'integrations', labelKey: 'nav.integrations', icon: Plug },
];

export interface SidebarProps {
  view: ShellView;
  onNavigate: (view: ShellView) => void;
  /** Live waiting sessions of every provider; hidden while starting (§10.1). */
  waiting: number | null;
  /** Unread notifications of every provider, from the dashboard's counts; hidden while starting. */
  unread: number | null;
  /** 64 px rail below 900 px: icons only, the names stay as accessible names. */
  compact: boolean;
}

/** Sidebar (D.4 §21): background colour, divider, lavender brand, three screens. */
export function Sidebar({ view, onNavigate, waiting, unread, compact }: SidebarProps) {
  const { t } = useI18n();
  return (
    <nav aria-label={t('nav.main')} className="side">
      <BrandMark compact={compact} className="side-brand" />
      <ul className="nav">
        {NAV.map((item) => {
          const count =
            item.value === 'sessions' && waiting
              ? waiting
              : item.value === 'notifications' && unread
                ? unread
                : null;
          const countText =
            item.value === 'notifications'
              ? t('nav.unread', { count: count ?? 0 })
              : t('nav.waiting', { count: count ?? 0 });
          const label = t(item.labelKey);
          return (
            <li key={item.value}>
              <button
                type="button"
                className="nav-item"
                aria-current={view === item.value ? 'page' : undefined}
                title={compact ? label : undefined}
                onClick={() => onNavigate(item.value)}
              >
                <Icon icon={item.icon} size={18} />
                <span className={compact ? 'sr-only' : 'nav-label'}>{label}</span>
                {count !== null && (
                  <span className="nav-count tnum">
                    <span aria-hidden="true">{count}</span>
                    <span className="sr-only">, {countText}</span>
                  </span>
                )}
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
