import { ChevronDown, Mail, MailOpen, SquareArrowOutUpRight, Trash2 } from 'lucide-react';
import { memo, useId } from 'react';

import { errorMessage } from '../../api/client';
import type { AppError, CenterItem, ChangeAction, SessionRef } from '../../api/types';
import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import { contentPreview } from '../../lib/content';
import { kindLabel, notificationStatus, projectTitle } from '../../lib/sessions';
import { absolute, clock } from '../../lib/time';
import { NoteContent } from '../dashboard/NoteContent';
import type { OpenSession } from '../dashboard/types';
import { Button, IconButton, ProviderMark, StatusIcon } from '../ui';

export interface NotificationRowProps {
  item: CenterItem;
  /** The session this notification belongs to is open in the detail panel. */
  open: boolean;
  checked: boolean;
  expanded: boolean;
  /** A change is running: the row's buttons wait. */
  busy: boolean;
  /** The row was just brought forward from a desktop popup. */
  flash: boolean;
  /** Its session is being looked for in VS Code. */
  going: boolean;
  /** Another session is being looked for: one at a time. */
  goWaits: boolean;
  /** Why its session was not shown. It stays until the next try. */
  goFailed: AppError | null;
  onCheck: (receipt: string, checked: boolean) => void;
  onToggle: (receipt: string) => void;
  onOpen: OpenSession;
  onAct: (action: ChangeAction, receipt: string) => void;
  /** Goes to the session this notification was stored for, in VS Code. */
  onGo: (item: CenterItem) => void;
}

/**
 * One notification in the centre: a checkbox, who and when, what kind, the first line of its
 * saved question or permission, and the row's own actions. The text is the provider's, shown as
 * received.
 */
export const NotificationRow = memo(function NotificationRow({
  item,
  open,
  checked,
  expanded,
  busy,
  flash,
  going,
  goWaits,
  goFailed,
  onCheck,
  onToggle,
  onOpen,
  onAct,
  onGo,
}: NotificationRowProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const bodyId = useId();
  const { notification } = item;
  const { receipt } = notification;
  const project = projectTitle(i18n, { projectName: item.projectName });
  const status = notificationStatus(notification.kind);
  const kind = kindLabel(i18n, status);
  const time = clock(i18n, notification.createdAt);
  const dismissed = notification.dismissedAt !== null;
  const unread = !dismissed && notification.readAt === null;
  const stateKey = dismissed
    ? 'center.state.dismissed'
    : unread
      ? 'center.state.unread'
      : 'center.state.read';
  const preview = contentPreview(i18n, notification.content);
  const ref: SessionRef = { provider: notification.provider, sessionId: notification.sessionId };

  return (
    <li
      data-receipt={receipt}
      tabIndex={-1}
      className={cn(
        'crow',
        checked && 'crow-checked',
        open && 'card-sel',
        unread && 'crow-unread',
        flash && 'crow-flash',
      )}
    >
      <input
        type="checkbox"
        className="crow-check"
        checked={checked}
        aria-label={t('center.select.row', { project, kind, when: time })}
        onChange={(event) => onCheck(receipt, event.currentTarget.checked)}
      />
      <ProviderMark provider={notification.provider} size={24} />
      <div className="crow-main">
        <div className="crow-l1">
          <button
            type="button"
            className="crow-proj"
            aria-label={t('center.row.open', { project })}
            onClick={() => onOpen(ref, 'notifications')}
          >
            {project}
          </button>
          <span className="crow-time tnum" title={absolute(i18n, notification.createdAt)}>
            {time}
          </span>
        </div>
        <div className="crow-l2">
          <span className="crow-kind">
            <StatusIcon kind={status} size={15} />
            <span>{kind}</span>
          </span>
          <span className={cn('crow-state', unread && 'crow-state-unread')}>{t(stateKey)}</span>
        </div>
        {preview !== undefined && <p className="crow-preview">{preview}</p>}
        {expanded && (
          <div id={bodyId} className="crow-body">
            {notification.content === null ? (
              <p className="crow-none">{t('center.row.noContent')}</p>
            ) : (
              <NoteContent content={notification.content} tense="past" />
            )}
          </div>
        )}
        {going && (
          <p className="crow-going" role="status">
            {t('drawer.goBusy')}
          </p>
        )}
        {goFailed !== null && (
          <p className="crow-going crow-failed" role="alert">
            {errorMessage(i18n, goFailed)}
          </p>
        )}
      </div>
      <div className="crow-acts">
        <Button
          size="sm"
          icon={SquareArrowOutUpRight}
          className="crow-go"
          aria-label={t('center.row.go', { project })}
          title={t('drawer.goHint')}
          disabled={going || goWaits}
          onClick={() => onGo(item)}
        >
          {t('drawer.goToSession')}
        </Button>
        <IconButton
          size="sm"
          icon={ChevronDown}
          className={cn('crow-expander', expanded && 'crow-expander-open')}
          label={t(expanded ? 'center.row.hide' : 'center.row.show', { project })}
          aria-expanded={expanded}
          aria-controls={expanded ? bodyId : undefined}
          onClick={() => onToggle(receipt)}
        />
        {!dismissed && (
          <IconButton
            size="sm"
            icon={unread ? MailOpen : Mail}
            label={t(unread ? 'center.row.markRead' : 'center.row.markUnread', { project })}
            disabled={busy}
            onClick={() => onAct(unread ? 'markRead' : 'markUnread', receipt)}
          />
        )}
        <IconButton
          size="sm"
          icon={Trash2}
          label={t('center.row.delete', { project })}
          disabled={busy}
          onClick={() => onAct('delete', receipt)}
        />
      </div>
    </li>
  );
});
