import { useId, useRef, type ReactNode } from 'react';

import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import { Button } from './Button';
import { Modal } from './Modal';

export interface ConfirmDialogProps {
  title: string;
  /** What will happen and to how many: the dialog's description. */
  children: ReactNode;
  confirmLabel: string;
  /** Permanent actions use the error colour; the safe button still has focus first. */
  destructive?: boolean;
  busy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/** Modal confirmation for actions that cannot be undone. Cancel has focus when it opens. */
export function ConfirmDialog({
  title,
  children,
  confirmLabel,
  destructive = false,
  busy = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  const { t } = useI18n();
  const bodyId = useId();
  const cancelRef = useRef<HTMLButtonElement>(null);
  return (
    <Modal
      role="alertdialog"
      title={title}
      describedBy={bodyId}
      busy={busy}
      initialFocus={cancelRef}
      onCancel={onCancel}
    >
      <div id={bodyId} className="modal-body">
        {children}
      </div>
      <div className="modal-actions">
        <Button ref={cancelRef} variant="base" disabled={busy} onClick={onCancel}>
          {t('common.cancel')}
        </Button>
        <Button
          variant={destructive ? 'base' : 'primary'}
          className={cn(destructive && 'btn-danger')}
          disabled={busy}
          onClick={onConfirm}
        >
          {confirmLabel}
        </Button>
      </div>
    </Modal>
  );
}
