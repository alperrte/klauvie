import { useEffect, useId, useLayoutEffect, useRef, type ReactNode } from 'react';
import { X } from 'lucide-react';

import { useI18n } from '../../i18n';
import { IconButton } from './Button';

export interface DrawerProps {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  /** Changes when another session is shown: content remounts and focus moves to the title. */
  sessionKey?: string;
  /** Decorative element before the title (provider mark). */
  leading?: ReactNode;
  footer?: ReactNode;
  closeLabel?: string;
  children: ReactNode;
}

/**
 * Non-modal detail panel (DASHBOARD §11.1). 400 px from the right; pushes the list at ≥ 1184 px,
 * overlays it with a shadow below that (see DrawerLayout). Opening is always a user action, so
 * focus moves to the title; Esc or × closes and focus returns to the element that opened it.
 */
export function Drawer({
  open,
  onClose,
  title,
  sessionKey,
  leading,
  footer,
  closeLabel,
  children,
}: DrawerProps) {
  const { t } = useI18n();
  const titleId = useId();
  const titleRef = useRef<HTMLHeadingElement>(null);
  const panelRef = useRef<HTMLElement>(null);
  const openerRef = useRef<HTMLElement | null>(null);
  const onCloseRef = useRef(onClose);

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  // Remember the opener and focus the title on open or when another session is shown.
  useLayoutEffect(() => {
    if (!open) return;
    const active = document.activeElement;
    if (active instanceof HTMLElement && !panelRef.current?.contains(active)) {
      openerRef.current = active;
    }
    titleRef.current?.focus();
  }, [open, sessionKey]);

  // Return focus to the opener when the drawer closes.
  useEffect(() => {
    if (!open) return;
    return () => {
      const opener = openerRef.current;
      if (opener?.isConnected) opener.focus();
    };
  }, [open]);

  // Esc closes, unless an inner list or menu already handled it.
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !event.defaultPrevented) {
        event.preventDefault();
        onCloseRef.current();
      }
    };
    document.addEventListener('keydown', onKeyDown);
    return () => document.removeEventListener('keydown', onKeyDown);
  }, [open]);

  if (!open) return null;

  return (
    <aside ref={panelRef} aria-labelledby={titleId} className="drawer">
      <div className="drawer-head">
        <div className="flex min-w-0 items-start gap-3">
          {leading}
          <h2 ref={titleRef} id={titleId} tabIndex={-1} className="drawer-title">
            {title}
          </h2>
        </div>
        <IconButton
          icon={X}
          label={closeLabel ?? t('common.closePanel')}
          size="sm"
          onClick={onClose}
        />
      </div>
      <div key={sessionKey} className="drawer-body scroll">
        {children}
      </div>
      {footer && <div className="drawer-foot">{footer}</div>}
    </aside>
  );
}

export interface DrawerLayoutProps {
  children: ReactNode;
  drawer: ReactNode;
}

/** Main content plus an optional drawer that pushes (≥ 1184 px) or overlays (narrower). */
export function DrawerLayout({ children, drawer }: DrawerLayoutProps) {
  return (
    <div className="drawer-layout">
      <div className="drawer-layout-main">{children}</div>
      {drawer}
    </div>
  );
}
