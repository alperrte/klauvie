import { useId, useRef, useState, type FormEvent } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { SessionView } from '../../api/types';
import { useI18n } from '../../i18n';
import { refOf, sessionName } from '../../lib/sessions';
import { Button, Modal } from '../ui';

/** Matches `MAX_SESSION_NAME_CHARS` in Rust, which checks the name again. */
const MAX_NAME = 64;

export interface RenameDialogProps {
  session: SessionView;
  onClose: () => void;
}

/**
 * The user's own name for a session. Empty text brings back the provider's title or the
 * session number; provider events never overwrite the name.
 */
export function RenameDialog({ session, onClose }: RenameDialogProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const inputId = useId();
  const hintId = useId();
  const errorId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(session.name ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const fallback = sessionName(i18n, { ...session, name: null });

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await api.renameSession(refOf(session), text.trim() === '' ? null : text);
      onClose();
    } catch (failure) {
      setError(errorMessage(i18n, toAppError(failure)));
      setBusy(false);
    }
  };

  return (
    <Modal
      role="dialog"
      title={t('rename.title')}
      busy={busy}
      initialFocus={inputRef}
      onCancel={onClose}
    >
      <form className="modal-body" onSubmit={(event) => void submit(event)}>
        <label htmlFor={inputId} className="rename-label">
          {t('rename.label')}
        </label>
        <input
          ref={inputRef}
          id={inputId}
          type="text"
          className="rename-input"
          value={text}
          maxLength={MAX_NAME}
          placeholder={fallback}
          autoComplete="off"
          spellCheck={false}
          aria-describedby={error === null ? hintId : `${errorId} ${hintId}`}
          aria-invalid={error !== null || undefined}
          onChange={(event) => setText(event.currentTarget.value)}
        />
        {error !== null && (
          <p id={errorId} role="alert" className="rename-error">
            {error}
          </p>
        )}
        <p id={hintId} className="rename-hint">
          {t('rename.hint', { fallback })}
        </p>
        <div className="modal-actions">
          <Button variant="base" disabled={busy} onClick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button type="submit" variant="primary" disabled={busy}>
            {t('rename.save')}
          </Button>
        </div>
      </form>
    </Modal>
  );
}
