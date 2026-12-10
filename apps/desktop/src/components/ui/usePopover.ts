import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';

import { useReducedMotion } from '../../lib/useReducedMotion';

export type PopoverSide = 'down' | 'up';

export interface PlacementInput {
  /** Trigger's top and bottom edge in viewport coordinates. */
  triggerTop: number;
  triggerBottom: number;
  /** Natural (unclamped) height of the popover. */
  popoverHeight: number;
  /** Visible area the popover must stay inside: nearest scroll container ∩ window. */
  boundaryTop: number;
  boundaryBottom: number;
  /** Space between trigger and popover. */
  gap?: number;
  /** Space kept free at the boundary edge. */
  margin?: number;
}

export interface Placement {
  side: PopoverSide;
  /** Set only when neither side fits: the list scrolls inside this height. */
  maxHeight?: number;
}

/**
 * DASHBOARD §7.4 positioning: below by default; above when there is not enough room below and
 * more room above; if neither side fits, the larger side gets a capped height and the list
 * scrolls inside it.
 */
export function computePlacement({
  triggerTop,
  triggerBottom,
  popoverHeight,
  boundaryTop,
  boundaryBottom,
  gap = 6,
  margin = 8,
}: PlacementInput): Placement {
  const below = Math.max(0, boundaryBottom - triggerBottom - gap - margin);
  const above = Math.max(0, triggerTop - boundaryTop - gap - margin);
  if (popoverHeight <= below) return { side: 'down' };
  if (above > below && popoverHeight <= above) return { side: 'up' };
  return above > below ? { side: 'up', maxHeight: above } : { side: 'down', maxHeight: below };
}

function boundaryFor(element: HTMLElement): { top: number; bottom: number } {
  let top = 0;
  let bottom = window.innerHeight;
  for (let node = element.parentElement; node; node = node.parentElement) {
    const { overflowY } = getComputedStyle(node);
    if (overflowY === 'auto' || overflowY === 'scroll' || overflowY === 'hidden') {
      const rect = node.getBoundingClientRect();
      if (rect.height > 0) {
        top = Math.max(top, rect.top);
        bottom = Math.min(bottom, rect.bottom);
      }
      break;
    }
  }
  return { top, bottom };
}

const EXIT_MS = 100;

/**
 * Shared open/close, placement and dismissal logic for anchored lists (Select, Menu).
 *
 * The list stays mounted for the exit animation; `open` (and so `aria-expanded`) turns false
 * immediately. Keeping it mounted also lets Tab move focus naturally from a list item.
 */
export function usePopover() {
  const reducedMotion = useReducedMotion();
  const [open, setOpen] = useState(false);
  const [mounted, setMounted] = useState(false);
  const anchorRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);

  const show = useCallback(() => {
    setMounted(true);
    setOpen(true);
  }, []);

  const hide = useCallback((options: { returnFocus?: boolean } = {}) => {
    setOpen(false);
    if (options.returnFocus) triggerRef.current?.focus();
  }, []);

  // Unmount after the exit animation.
  useEffect(() => {
    if (open || !mounted) return;
    const timer = window.setTimeout(() => setMounted(false), reducedMotion ? 0 : EXIT_MS);
    return () => window.clearTimeout(timer);
  }, [open, mounted, reducedMotion]);

  // Place before paint. Written to the DOM directly so React never overwrites it mid-exit.
  useLayoutEffect(() => {
    const popover = popoverRef.current;
    const trigger = triggerRef.current;
    if (!open || !popover || !trigger) return;
    popover.style.maxHeight = '';
    const rect = trigger.getBoundingClientRect();
    const boundary = boundaryFor(trigger);
    const placement = computePlacement({
      triggerTop: rect.top,
      triggerBottom: rect.bottom,
      popoverHeight: popover.scrollHeight,
      boundaryTop: boundary.top,
      boundaryBottom: boundary.bottom,
    });
    popover.dataset.side = placement.side;
    if (placement.maxHeight !== undefined) popover.style.maxHeight = `${placement.maxHeight}px`;
  }, [open]);

  // Pointer down outside closes without moving focus; the selection does not change.
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!anchorRef.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', onPointerDown);
    return () => document.removeEventListener('pointerdown', onPointerDown);
  }, [open]);

  return { open, mounted, show, hide, anchorRef, triggerRef, popoverRef };
}
