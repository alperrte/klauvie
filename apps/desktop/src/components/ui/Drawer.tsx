import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from 'react';
import { X } from 'lucide-react';

import { useI18n } from '../../i18n';
import {
  clampWidth,
  keyedWidth,
  readWidth,
  storeWidth,
  type WidthRange,
} from '../../lib/panelWidth';
import { IconButton } from './Button';

/** The usual drawer width and how far a resizable one may go (CSS keeps it inside the window). */
export const DRAWER_WIDTH: WidthRange = { min: 360, max: 720, initial: 400 };

export interface DrawerResize {
  /** Where this panel's width is kept; each resizable panel has its own. */
  storageKey: string;
  /** Accessible name of the handle on the left edge. */
  label: string;
}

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
  /** Lets the user drag the left edge, or use the arrow keys on it, to change the width. */
  resize?: DrawerResize;
  /**
   * Where the panel comes from: the side (default), or down from the header's bell for the
   * notification centre (KL-014G.2 §28). Motion only; reduced motion shows it at once.
   */
  enter?: 'side' | 'down';
  children: ReactNode;
}

/** The left-edge handle: a focusable window splitter (pointer drag, arrows, Home and End). */
function ResizeHandle({
  label,
  width,
  onResize,
  onCommit,
}: {
  label: string;
  width: number;
  onResize: (width: number) => void;
  onCommit: (width: number) => void;
}) {
  // Where the drag started; it lives only while the button is held and is never stored.
  const drag = useRef<{ x: number; width: number } | null>(null);
  const [dragging, setDragging] = useState(false);

  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture?.(event.pointerId);
    drag.current = { x: event.clientX, width };
    setDragging(true);
  };
  const onPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const start = drag.current;
    if (start === null) return;
    onResize(clampWidth(start.width + start.x - event.clientX, DRAWER_WIDTH));
  };
  const onPointerEnd = () => {
    if (drag.current === null) return;
    drag.current = null;
    setDragging(false);
    onCommit(width);
  };
  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const next = keyedWidth(event.key, event.shiftKey, width, DRAWER_WIDTH);
    if (next === null) return;
    event.preventDefault();
    onResize(next);
    onCommit(next);
  };

  // A focusable separator is the ARIA window-splitter widget, which jsx-a11y still counts as static.
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuemin={DRAWER_WIDTH.min}
      aria-valuemax={DRAWER_WIDTH.max}
      aria-valuenow={width}
      // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
      tabIndex={0}
      className="drawer-resize"
      data-dragging={dragging ? '' : undefined}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerEnd}
      onPointerCancel={onPointerEnd}
      onLostPointerCapture={onPointerEnd}
      onKeyDown={onKeyDown}
    />
  );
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
  resize,
  enter = 'side',
  children,
}: DrawerProps) {
  const { t } = useI18n();
  const titleId = useId();
  const titleRef = useRef<HTMLHeadingElement>(null);
  const panelRef = useRef<HTMLElement>(null);
  const openerRef = useRef<HTMLElement | null>(null);
  const onCloseRef = useRef(onClose);
  const storageKey = resize?.storageKey;
  const [width, setWidth] = useState(() =>
    storageKey === undefined ? DRAWER_WIDTH.initial : readWidth(storageKey, DRAWER_WIDTH),
  );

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
    <aside
      ref={panelRef}
      aria-labelledby={titleId}
      className="drawer"
      data-enter={enter}
      style={resize ? { width } : undefined}
    >
      {resize && (
        <ResizeHandle
          label={resize.label}
          width={width}
          onResize={setWidth}
          onCommit={(next) => storeWidth(resize.storageKey, next)}
        />
      )}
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
