import { useId, useState, type ReactNode } from 'react';
import { ChevronRight, Info } from 'lucide-react';

import { cn } from '../../lib/cn';
import { Icon } from './Icon';

/** Open/closed state wired to a trigger and a panel with `aria-expanded` / `aria-controls`. */
export function useDisclosure(defaultOpen = false) {
  const id = useId();
  const [open, setOpen] = useState(defaultOpen);
  return {
    open,
    setOpen,
    triggerProps: {
      'aria-expanded': open,
      'aria-controls': id,
      onClick: () => setOpen((value) => !value),
    },
    panelProps: { id, hidden: !open },
  };
}

export interface InfoButtonProps {
  /** The question the text answers, used as the accessible name ("Bu durum ne kadar güncel?"). */
  question: string;
  'aria-expanded': boolean;
  'aria-controls': string;
  onClick: () => void;
  className?: string;
}

/** 28 px info button (DASHBOARD §11.3). No hover tooltip: it works by click, keyboard and touch. */
export function InfoButton({ question, className, ...props }: InfoButtonProps) {
  return (
    <button type="button" aria-label={question} className={cn('info-btn', className)} {...props}>
      <Icon icon={Info} size={16} />
    </button>
  );
}

export function InfoText({
  id,
  hidden,
  children,
}: {
  id: string;
  hidden: boolean;
  children: ReactNode;
}) {
  return (
    <div id={id} hidden={hidden} className="info-text">
      {children}
    </div>
  );
}

export interface DisclosureProps {
  summary: ReactNode;
  defaultOpen?: boolean;
  children: ReactNode;
  className?: string;
}

/** Show/hide section such as "Kapatılanlar · 1" or "Diğer". */
export function Disclosure({ summary, defaultOpen = false, children, className }: DisclosureProps) {
  const { triggerProps, panelProps } = useDisclosure(defaultOpen);
  return (
    <div className={cn('disclosure', className)}>
      <button type="button" className="disclosure-trigger" {...triggerProps}>
        <Icon icon={ChevronRight} size={16} className="disclosure-chevron" />
        <span>{summary}</span>
      </button>
      <div {...panelProps} className="disclosure-panel">
        {children}
      </div>
    </div>
  );
}
