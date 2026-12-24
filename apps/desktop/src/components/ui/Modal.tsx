import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
} from 'react';

const FOCUSABLE = 'button:not([aria-disabled="true"]), [href], input, select, [tabindex="0"]';

/** Radios with one name are a single Tab stop, whichever of them holds the focus. */
const sameStop = (a: Element | null, b: HTMLElement) =>
  a === b ||
  (a instanceof HTMLInputElement &&
    b instanceof HTMLInputElement &&
    a.type === 'radio' &&
    b.type === 'radio' &&
    a.name === b.name);

export interface ModalProps {
  /** `alertdialog` for confirmations, `dialog` for a small form. */
  role: 'dialog' | 'alertdialog';
  title: string;
  /** Id of the element that describes the dialog, if any. */
  describedBy?: string;
  /** While busy, Esc and a click outside do nothing. */
  busy?: boolean;
  /** Gets focus when the dialog opens. */
  initialFocus: RefObject<HTMLElement | null>;
  onCancel: () => void;
  children: ReactNode;
}

/**
 * Modal shell: the given control has focus when it opens, Tab stays inside, Esc and a click
 * outside cancel, and focus returns to the control that opened it.
 */
export function Modal({
  role,
  title,
  describedBy,
  busy = false,
  initialFocus,
  onCancel,
  children,
}: ModalProps) {
  const titleId = useId();
  const panelRef = useRef<HTMLDivElement>(null);
  const openerRef = useRef<HTMLElement | null>(null);
  const onCancelRef = useRef(onCancel);

  useEffect(() => {
    onCancelRef.current = onCancel;
  }, [onCancel]);

  useLayoutEffect(() => {
    const active = document.activeElement;
    if (active instanceof HTMLElement) openerRef.current = active;
    initialFocus.current?.focus();
    return () => {
      const opener = openerRef.current;
      if (opener?.isConnected) opener.focus();
    };
    // Focus moves once, when the dialog opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      if (!busy) onCancelRef.current();
      return;
    }
    if (event.key !== 'Tab') return;
    const items = [...(panelRef.current?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])];
    const first = items[0];
    const last = items[items.length - 1];
    if (!first || !last) return;
    if (event.shiftKey && sameStop(document.activeElement, first)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && sameStop(document.activeElement, last)) {
      event.preventDefault();
      first.focus();
    }
  };

  return (
    // The backdrop only routes events: Esc and Tab reach it from the dialog inside, and a click
    // outside the panel is a convenience for the mouse (Cancel is the keyboard way).
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions
    <div
      className="modal-backdrop"
      onKeyDown={onKeyDown}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) onCancel();
      }}
    >
      <div
        ref={panelRef}
        role={role}
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={describedBy}
        // Focusable by click only, so a click on the text keeps Esc and Tab inside the dialog.
        tabIndex={-1}
        className="modal"
      >
        <h2 id={titleId} className="modal-title">
          {title}
        </h2>
        {children}
      </div>
    </div>
  );
}
