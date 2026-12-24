import { useEffect, useRef } from 'react';

import { errorMessage } from '../../api/client';
import { useI18n } from '../../i18n';
import { ApprovalForm } from './ApprovalForm';
import { Modal, PROVIDER_NAME } from '../ui';
import type { Approval } from './useApproval';

/**
 * Klauvie's approval of one tool: the same form in the setup and in Integrations. Only an
 * approval being changed starts with its own events.
 */
export function ApprovalDialog({ approval }: { approval: Approval }) {
  const i18n = useI18n();
  const { t } = i18n;
  const first = useRef<HTMLInputElement>(null);
  const failure = useRef<HTMLParagraphElement>(null);
  const { asked, current, busy, error, approve, cancel } = approval;
  // In a small window the form fills the dialog: a refusal must not stay below its edge.
  useEffect(() => {
    if (error) failure.current?.scrollIntoView({ block: 'nearest' });
  }, [error]);
  if (!asked) return null;
  return (
    <Modal
      role="dialog"
      title={t('integrations.form.title', { provider: PROVIDER_NAME[asked.provider] })}
      busy={busy}
      initialFocus={first}
      onCancel={cancel}
    >
      <ApprovalForm
        candidate={asked}
        current={current}
        busy={busy}
        firstRef={first}
        onApprove={approve}
        onCancel={cancel}
      />
      <p ref={failure} className="modal-error" role="status">
        {error ? errorMessage(i18n, error) : null}
      </p>
    </Modal>
  );
}
