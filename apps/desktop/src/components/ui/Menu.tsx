import { useEffect, useId, useRef, type KeyboardEvent } from 'react';
import { MoreHorizontal, type LucideIcon } from 'lucide-react';

import { cn } from '../../lib/cn';
import { Icon } from './Icon';
import { usePopover } from './usePopover';

export interface MenuItem {
  id: string;
  label: string;
  icon?: LucideIcon;
  onSelect: () => void;
}

export interface MenuProps {
  /** Names the trigger and the menu, e.g. "klauvie oturum eylemleri". */
  label: string;
  items: readonly MenuItem[];
  /** Lets a card lift itself above its neighbours while its menu is open. */
  onOpenChange?: (open: boolean) => void;
  className?: string;
}

/** `⋯` action menu (DASHBOARD §6.5, §16.1). Runs actions; never used for picking a value. */
export function Menu({ label, items, onOpenChange, className }: MenuProps) {
  const id = useId();
  const menuId = `${id}-menu`;
  const { open, mounted, show, hide, anchorRef, triggerRef, popoverRef } = usePopover();
  const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);

  useEffect(() => {
    onOpenChange?.(open);
    if (open) itemRefs.current[0]?.focus();
    // onOpenChange identity is the caller's; only the open state drives this.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const focusItem = (index: number) => {
    const count = items.length;
    itemRefs.current[((index % count) + count) % count]?.focus();
  };

  const onMenuKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const index = itemRefs.current.findIndex((element) => element === document.activeElement);
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        focusItem(index + 1);
        return;
      case 'ArrowUp':
        event.preventDefault();
        focusItem(index - 1);
        return;
      case 'Home':
        event.preventDefault();
        focusItem(0);
        return;
      case 'End':
        event.preventDefault();
        focusItem(items.length - 1);
        return;
      case 'Escape':
        event.preventDefault();
        hide({ returnFocus: true });
        return;
      case 'Tab':
        hide();
        return;
    }
  };

  const onTriggerKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      show();
    }
  };

  return (
    <div ref={anchorRef} className={cn('popover-anchor', className)}>
      <button
        ref={triggerRef}
        type="button"
        className="btn btn-ghost btn-icon btn-sm"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={menuId}
        onClick={() => (open ? hide({ returnFocus: true }) : show())}
        onKeyDown={onTriggerKeyDown}
      >
        <Icon icon={MoreHorizontal} size={16} />
      </button>
      {mounted && (
        <div
          ref={popoverRef}
          id={menuId}
          role="menu"
          tabIndex={-1}
          aria-label={label}
          data-state={open ? 'open' : 'closed'}
          className="popover popover-menu scroll"
          onKeyDown={onMenuKeyDown}
        >
          {items.map((item, index) => (
            <button
              key={item.id}
              ref={(element) => {
                itemRefs.current[index] = element;
              }}
              type="button"
              role="menuitem"
              tabIndex={-1}
              className="menu-item"
              onClick={() => {
                hide({ returnFocus: true });
                item.onSelect();
              }}
            >
              {item.icon && <Icon icon={item.icon} size={16} />}
              <span className="option-label">{item.label}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
