import { History, LayoutList, Plug, type LucideIcon } from 'lucide-react';

import { useI18n } from '../../i18n';
import { BrandMark, Icon } from '../ui';

/** The notification history is not a screen: it opens from the bell on the Sessions screen. */
export type ShellView = 'sessions' | 'history' | 'integrations';

interface NavItem {
  value: ShellView;
  labelKey: 'nav.sessions' | 'nav.history' | 'nav.integrations';
  icon: LucideIcon;
}

// Settings joins when its screen is approved.
const NAV: readonly NavItem[] = [
  { value: 'sessions', labelKey: 'nav.sessions', icon: LayoutList },
  { value: 'history', labelKey: 'nav.history', icon: History },
  { value: 'integrations', labelKey: 'nav.integrations', icon: Plug },
];

export interface SidebarProps {
  view: ShellView;
  onNavigate: (view: ShellView) => void;
  /** Live waiting sessions of every provider; hidden while starting (§10.1). */
  waiting: number | null;
  /** 64 px rail below 900 px: icons only, the names stay as accessible names. */
  compact: boolean;
}

/** Sidebar (D.4 §21, KL-014G.2 §14): background colour, divider, lavender brand, the screens. */
export function Sidebar({ view, onNavigate, waiting, compact }: SidebarProps) {
  const { t } = useI18n();
  return (
    <nav aria-label={t('nav.main')} className="side">
      <BrandMark compact={compact} className="side-brand" />
      <ul className="nav">
        {NAV.map((item) => {
          const count = item.value === 'sessions' && waiting ? waiting : null;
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
                    <span className="sr-only">, {t('nav.waiting', { count })}</span>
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
