import { History, LayoutList, Plug, Settings, type LucideIcon } from 'lucide-react';

import { useI18n } from '../../i18n';
import { BrandMark, Icon } from '../ui';

/** The notification history is not a screen: it opens from the bell on the Sessions screen. */
export type ShellView = 'sessions' | 'history' | 'integrations' | 'settings';

interface NavItem {
  value: ShellView;
  labelKey: 'nav.sessions' | 'nav.history' | 'nav.integrations' | 'nav.settings';
  icon: LucideIcon;
}

const NAV: readonly NavItem[] = [
  { value: 'sessions', labelKey: 'nav.sessions', icon: LayoutList },
  { value: 'history', labelKey: 'nav.history', icon: History },
  { value: 'integrations', labelKey: 'nav.integrations', icon: Plug },
];

/** Kept apart at the bottom of the rail (KL-014G.2 §14). */
const NAV_BOTTOM: readonly NavItem[] = [
  { value: 'settings', labelKey: 'nav.settings', icon: Settings },
];

export interface SidebarProps {
  view: ShellView;
  onNavigate: (view: ShellView) => void;
  /** Live waiting sessions of every provider; hidden while starting (§10.1). */
  waiting: number | null;
  /** 64 px rail below 900 px: icons only, the names stay as accessible names. */
  compact: boolean;
}

interface NavButtonProps {
  item: NavItem;
  current: boolean;
  count: number | null;
  compact: boolean;
  onNavigate: (view: ShellView) => void;
}

function NavButton({ item, current, count, compact, onNavigate }: NavButtonProps) {
  const { t } = useI18n();
  const label = t(item.labelKey);
  return (
    <li>
      <button
        type="button"
        className="nav-item"
        aria-current={current ? 'page' : undefined}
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
}

/** Sidebar (D.4 §21, KL-014G.2 §14): background colour, divider, lavender brand, the screens. */
export function Sidebar({ view, onNavigate, waiting, compact }: SidebarProps) {
  const { t } = useI18n();
  return (
    <nav aria-label={t('nav.main')} className="side">
      <BrandMark compact={compact} className="side-brand" />
      <ul className="nav">
        {NAV.map((item) => (
          <NavButton
            key={item.value}
            item={item}
            current={view === item.value}
            count={item.value === 'sessions' && waiting ? waiting : null}
            compact={compact}
            onNavigate={onNavigate}
          />
        ))}
      </ul>
      <ul className="nav nav-bottom">
        {NAV_BOTTOM.map((item) => (
          <NavButton
            key={item.value}
            item={item}
            current={view === item.value}
            count={null}
            compact={compact}
            onNavigate={onNavigate}
          />
        ))}
      </ul>
    </nav>
  );
}
