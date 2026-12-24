import type { ComponentPropsWithRef, ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';

import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import type { PaperTone } from '../../lib/paper';
import { STATUS, statusLabel, type StatusKind } from '../../lib/status';
import { Icon } from './Icon';
import { ProviderMark, type Provider } from './ProviderMark';

const PAPER_TONE_CLASS = {
  warning: 'paper-tone-warning',
  review: 'paper-tone-review',
  active: 'paper-tone-active',
  secondary: 'paper-tone-secondary',
} as const;

interface NoteContent {
  tone: PaperTone;
  provider: Provider;
  /** Project name, the note's title line. */
  title: string;
  /** Vie's sentence. Voice only: it never carries information missing elsewhere. */
  says?: string;
  status: StatusKind;
  /** Replaces the status label, e.g. the past tense of a session from the previous run. */
  statusText?: string;
  /** Verified time label, if any ("12:04"). Unverified durations are never shown. */
  time?: string;
  /** The provider's own text (first question, permission summary), clamped; never translated. */
  preview?: string;
  /** "+2 more questions" under the preview. */
  previewMore?: string;
}

function NoteBody({
  provider,
  title,
  says,
  status,
  statusText,
  time,
  preview,
  previewMore,
}: Omit<NoteContent, 'tone'>) {
  const i18n = useI18n();
  const spec = STATUS[status];
  return (
    <>
      <span className="paper-who">
        <ProviderMark provider={provider} surface="paper" />
        <span className="min-w-0 truncate">{title}</span>
      </span>{' '}
      {says && (
        <>
          <span className="paper-says block">{says}</span>{' '}
        </>
      )}
      {preview && (
        <>
          <span className="paper-preview block">
            <span className="paper-preview-text">{preview}</span>
            {previewMore && (
              <>
                {' '}
                <span className="paper-preview-more block">{previewMore}</span>
              </>
            )}
          </span>{' '}
        </>
      )}
      <span className="paper-foot">
        <span className="paper-status">
          <Icon icon={spec.icon} size={14} className={PAPER_TONE_CLASS[spec.tone]} />
          <span>{statusText ?? statusLabel(i18n, status)}</span>
        </span>{' '}
        {time && <span className="paper-time tnum">{time}</span>}
      </span>
    </>
  );
}

export interface PaperNoteProps extends NoteContent {
  /** Position on the desk (0–2): sets the small hand-placed tilt. */
  index?: number;
  /** When set the note is a button (opens the session). */
  onOpen?: () => void;
  /** Pointer, focus and key handlers of the note button, e.g. for a hover preview. */
  buttonProps?: Pick<
    ComponentPropsWithRef<'button'>,
    'onPointerEnter' | 'onPointerLeave' | 'onFocus' | 'onBlur' | 'onKeyDown'
  >;
  /** Id of the element that describes the note (the hover preview), while it is shown. */
  describedBy?: string;
  /** Accessible name of the note button (visible text first, then provider: "klauvie … İzin bekliyor 14:16. Claude Code. …"). */
  label?: string;
  className?: string;
}

/** Post-it note on Vie's desk (D.4). The paper colour carries no meaning. */
export function PaperNote({
  tone,
  index = 0,
  onOpen,
  label,
  describedBy,
  buttonProps,
  className,
  ...content
}: PaperNoteProps) {
  const classes = cn('paper-note', `paper-${tone}`, `paper-tilt-${index % 3}`, className);
  if (onOpen) {
    return (
      <button
        {...buttonProps}
        type="button"
        className={classes}
        aria-label={label}
        aria-describedby={describedBy}
        onClick={onOpen}
      >
        <NoteBody {...content} />
      </button>
    );
  }
  return (
    <div className={classes}>
      <NoteBody {...content} />
    </div>
  );
}

export interface PaperSlipProps {
  tone: PaperTone;
  children: ReactNode;
  className?: string;
}

/** Larger note used in the detail panel; holds Vie's sentence, status line and paper actions. */
export function PaperSlip({ tone, children, className }: PaperSlipProps) {
  return <div className={cn('paper-slip', `paper-${tone}`, className)}>{children}</div>;
}

export function PaperSays({ children }: { children: ReactNode }) {
  return <p className="paper-says">{children}</p>;
}

/** Without a `status` only the children show: a note of a finished wait has no current status. */
export function PaperFoot({
  status,
  children,
}: {
  status?: StatusKind | undefined;
  children?: ReactNode;
}) {
  const i18n = useI18n();
  const spec = status && STATUS[status];
  return (
    <div className="paper-foot">
      {status && spec && (
        <span className="paper-status">
          <Icon icon={spec.icon} size={14} className={PAPER_TONE_CLASS[spec.tone]} />
          <span>{statusLabel(i18n, status)}</span>
        </span>
      )}
      {children}
    </div>
  );
}

export function PaperActions({ children }: { children: ReactNode }) {
  return <div className="paper-actions">{children}</div>;
}

export interface PaperButtonProps extends Omit<ComponentPropsWithRef<'button'>, 'type'> {
  icon?: LucideIcon;
}

/** Flat button in paper ink, used at the bottom edge of a slip (Okundu, Kapat). */
export function PaperButton({ icon, className, children, ...rest }: PaperButtonProps) {
  return (
    <button {...rest} type="button" className={cn('paper-btn', className)}>
      {icon && <Icon icon={icon} size={15} />}
      {children}
    </button>
  );
}
