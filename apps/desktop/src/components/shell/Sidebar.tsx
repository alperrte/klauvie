import { LayoutList, Plug, type LucideIcon } from 'lucide-react';

import { BrandMark, Icon } from '../ui';

export type ShellView = 'sessions' | 'integrations';

interface NavItem {
  value: ShellView;
  label: string;
  icon: LucideIcon;
}

// Bildirimler and Ayarlar join when their screens are approved.
const NAV: readonly NavItem[] = [
  { value: 'sessions', label: 'Oturumlar', icon: LayoutList },
  { value: 'integrations', label: 'Entegrasyonlar', icon: Plug },
];

export interface SidebarProps {
  view: ShellView;
  onNavigate: (view: ShellView) => void;
  /** Live waiting sessions of every provider; hidden while starting (§10.1). */
  waiting: number | null;
  /** 64 px rail below 900 px: icons only, the names stay as accessible names. */
  compact: boolean;
}

/** Sidebar (D.4 §21): background colour, divider, lavender brand, two screens. */
export function Sidebar({ view, onNavigate, waiting, compact }: SidebarProps) {
  return (
    <nav aria-label="Ana gezinme" className="side">
      <BrandMark compact={compact} className="side-brand" />
      <ul className="nav">
        {NAV.map((item) => {
          const count = item.value === 'sessions' && waiting ? waiting : null;
          return (
            <li key={item.value}>
              <button
                type="button"
                className="nav-item"
                aria-current={view === item.value ? 'page' : undefined}
                title={compact ? item.label : undefined}
                onClick={() => onNavigate(item.value)}
              >
                <Icon icon={item.icon} size={18} />
                <span className={compact ? 'sr-only' : 'nav-label'}>{item.label}</span>
                {count !== null && (
                  <span className="nav-count tnum">
                    <span aria-hidden="true">{count}</span>
                    <span className="sr-only">, {count} oturum seni bekliyor</span>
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
