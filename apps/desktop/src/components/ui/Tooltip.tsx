import {
  cloneElement,
  useEffect,
  useId,
  useState,
  type FocusEvent,
  type KeyboardEvent,
  type PointerEvent,
  type ReactElement,
} from 'react';

const HOVER_DELAY_MS = 500;

interface TriggerProps {
  'aria-describedby'?: string;
  onPointerEnter?: (event: PointerEvent<HTMLElement>) => void;
  onPointerLeave?: (event: PointerEvent<HTMLElement>) => void;
  onFocus?: (event: FocusEvent<HTMLElement>) => void;
  onBlur?: (event: FocusEvent<HTMLElement>) => void;
  onKeyDown?: (event: KeyboardEvent<HTMLElement>) => void;
}

export interface TooltipProps {
  content: string;
  /** A single focusable element. It receives `aria-describedby` and the show/hide handlers. */
  children: ReactElement<TriggerProps>;
}

/**
 * Short supplementary hint. Shows on hover (after a delay) and immediately on keyboard focus;
 * Esc hides it. Never the only place for essential information: use InfoDisclosure for that.
 */
export function Tooltip({ content, children }: TooltipProps) {
  const id = useId();
  const [visible, setVisible] = useState(false);
  const [hoverIntent, setHoverIntent] = useState(false);

  // Hover shows the hint only after a short delay.
  useEffect(() => {
    if (!hoverIntent) return;
    const timer = window.setTimeout(() => setVisible(true), HOVER_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [hoverIntent]);

  const hide = () => {
    setHoverIntent(false);
    setVisible(false);
  };
  const own = children.props;

  return (
    <span className="tooltip-anchor">
      {cloneElement(children, {
        'aria-describedby': id,
        onPointerEnter: (event) => {
          own.onPointerEnter?.(event);
          setHoverIntent(true);
        },
        onPointerLeave: (event) => {
          own.onPointerLeave?.(event);
          hide();
        },
        onFocus: (event) => {
          own.onFocus?.(event);
          setVisible(true);
        },
        onBlur: (event) => {
          own.onBlur?.(event);
          hide();
        },
        onKeyDown: (event) => {
          own.onKeyDown?.(event);
          if (event.key === 'Escape' && visible) {
            event.preventDefault();
            hide();
          }
        },
      })}
      <span role="tooltip" id={id} className="tooltip" hidden={!visible}>
        {content}
      </span>
    </span>
  );
}
