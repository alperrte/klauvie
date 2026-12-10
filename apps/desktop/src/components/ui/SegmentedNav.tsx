import { useRef, type KeyboardEvent } from 'react';
import type { LucideIcon } from 'lucide-react';

import { cn } from '../../lib/cn';
import { Icon } from './Icon';

export type SegmentAccent = 'primary' | 'warning' | 'review' | 'active' | 'secondary';

export interface SegmentItem<V extends string = string> {
  value: V;
  /** Full name ("Seni bekleyenler"); always the accessible name and the hint. */
  label: string;
  /** Narrow name ("Bekleyen"), kept on the selected item below 790 px. */
  shortLabel: string;
  icon: LucideIcon;
  /** Icon and indicator colour (DASHBOARD §7.1). */
  accent: SegmentAccent;
  count: number;
  /** Count turns warning-coloured when above zero ("Seni bekleyenler"). */
  highlightCount?: boolean;
}

export interface SegmentedNavProps<V extends string = string> {
  items: readonly SegmentItem<V>[];
  value: V;
  onChange: (value: V) => void;
  label?: string;
  /** Accessible wording for a count. */
  formatCount?: (count: number) => string;
  className?: string;
}

const ICON_CLASS: Record<SegmentAccent, string> = {
  primary: 'text-ink-muted',
  warning: 'text-warning',
  review: 'text-review',
  active: 'text-active',
  secondary: 'text-ink-muted',
};

/** Single-choice category bar (DASHBOARD §7.1–7.2): radiogroup with roving tabindex. */
export function SegmentedNav<V extends string>({
  items,
  value,
  onChange,
  label = 'Oturum kategorisi',
  formatCount = (count) => `${count} oturum`,
  className,
}: SegmentedNavProps<V>) {
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const selectedIndex = Math.max(
    0,
    items.findIndex((item) => item.value === value),
  );

  const move = (index: number) => {
    const count = items.length;
    const next = ((index % count) + count) % count;
    const item = items[next];
    if (!item) return;
    onChange(item.value);
    refs.current[next]?.focus();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    const keys: Record<string, () => void> = {
      ArrowRight: () => move(selectedIndex + 1),
      ArrowDown: () => move(selectedIndex + 1),
      ArrowLeft: () => move(selectedIndex - 1),
      ArrowUp: () => move(selectedIndex - 1),
      Home: () => move(0),
      End: () => move(items.length - 1),
    };
    const action = keys[event.key];
    if (action) {
      event.preventDefault();
      action();
    }
  };

  return (
    <div className={cn('seg-container', className)}>
      <div role="radiogroup" aria-label={label} className="seg">
        {items.map((item, index) => {
          const checked = index === selectedIndex;
          const accessibleName = `${item.label}, ${formatCount(item.count)}`;
          return (
            <button
              key={item.value}
              ref={(element) => {
                refs.current[index] = element;
              }}
              type="button"
              role="radio"
              aria-checked={checked}
              aria-label={accessibleName}
              title={accessibleName}
              tabIndex={checked ? 0 : -1}
              className={cn('seg-item', `seg-accent-${item.accent}`)}
              onClick={() => onChange(item.value)}
              onKeyDown={onKeyDown}
            >
              <Icon icon={item.icon} size={16} className={ICON_CLASS[item.accent]} />
              <span className="seg-full">{item.label}</span>
              <span className="seg-short">{item.shortLabel}</span>
              <span
                className={cn(
                  'seg-count',
                  item.highlightCount && item.count > 0 && 'seg-count-waiting',
                )}
              >
                {item.count}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
