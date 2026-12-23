import { useId, useState } from 'react';
import {
  Bell,
  ChevronRight,
  EyeOff,
  FolderOpen,
  PanelRight,
  PencilLine,
  Trash2,
} from 'lucide-react';

import type { SessionView } from '../../api/types';
import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import type { PaperTone } from '../../lib/paper';
import {
  agentName,
  cardTime,
  projectTitle,
  refOf,
  sessionLabel,
  sessionName,
  sessionStatus,
} from '../../lib/sessions';
import { STATUS, TONE_CLASS } from '../../lib/status';
import {
  Icon,
  IconButton,
  Menu,
  PROVIDER_NAME,
  ProviderMark,
  StatusIcon,
  type MenuItem,
} from '../ui';
import type { SessionActions } from './actions';
import type { OpenSession } from './types';

export interface SessionCardProps {
  session: SessionView;
  now: number;
  /** Waiting for the user: amber P1 frame (§6.2). */
  p1: boolean;
  selected: boolean;
  /** Paper tone of the session's most important unread note, if any. */
  noteTone: PaperTone | undefined;
  onOpen: OpenSession;
  onRename: (session: SessionView) => void;
  /** Takes the session off the dashboard; nothing is deleted. */
  onHide?: (session: SessionView) => void;
  /** Deletes the finished session for good, after a confirmation. */
  onForget?: (session: SessionView) => void;
  actions: SessionActions;
}

/** The session's open subagents, folded under it by default. */
function AgentList({ session, running }: { session: SessionView; running: boolean }) {
  const i18n = useI18n();
  const panelId = useId();
  const [open, setOpen] = useState(false);
  return (
    <div className="card-agents">
      <button
        type="button"
        className="card-agents-toggle"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((value) => !value)}
      >
        <Icon icon={ChevronRight} size={14} className="others-chevron" />
        {i18n.t('agents.toggle', { count: session.agents.length })}
      </button>
      <ul
        id={panelId}
        hidden={!open}
        aria-label={i18n.t(running ? 'agents.listLabel' : 'agents.lastListLabel')}
      >
        {session.agents.map((agent, index) => (
          // Agent ids stay in Rust; the list order is the provider's and stable per view.
          <li key={index}>{agentName(i18n, agent)}</li>
        ))}
      </ul>
    </div>
  );
}

/** Session row (§6). The title button covers the card; no Okundu/Kapat here (§6.5). */
export function SessionCard({
  session,
  now,
  p1,
  selected,
  noteTone,
  onOpen,
  onRename,
  onHide,
  onForget,
  actions,
}: SessionCardProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const id = useId();
  const titleId = `${id}-title`;
  const statusId = `${id}-status`;
  const kind = sessionStatus(session, now);
  const lastKnown = session.freshness === 'lastKnown';
  const label = sessionLabel(i18n, session, now);
  const time = cardTime(i18n, session, now);
  const title = projectTitle(i18n, session);
  const ref = refOf(session);
  const unread = session.unreadNotifications;
  const menu: MenuItem[] = [
    { id: 'details', label: t('menu.details'), icon: PanelRight, onSelect: () => onOpen(ref) },
    {
      id: 'notifications',
      label: t('menu.notifications'),
      icon: Bell,
      onSelect: () => onOpen(ref, 'notifications'),
    },
    { id: 'rename', label: t('menu.rename'), icon: PencilLine, onSelect: () => onRename(session) },
  ];
  if (onHide) {
    menu.push({ id: 'hide', label: t('menu.hide'), icon: EyeOff, onSelect: () => onHide(session) });
  }
  if (onForget) {
    menu.push({
      id: 'forget',
      label: t('menu.forget'),
      icon: Trash2,
      onSelect: () => onForget(session),
    });
  }

  return (
    <article
      aria-labelledby={titleId}
      aria-current={selected || undefined}
      className={cn('card', p1 && 'card-p1', selected && 'card-sel')}
    >
      <ProviderMark provider={session.provider} size={36} />
      <div className="card-main">
        <div className="card-l1">
          <h3 className="card-proj">
            <button
              id={titleId}
              type="button"
              aria-describedby={statusId}
              className={cn('card-open', session.projectName === null && 'card-unnamed')}
              onClick={() => onOpen(ref)}
            >
              {title}
            </button>
          </h3>
          <span className="card-meta">
            {t('card.meta', {
              provider: PROVIDER_NAME[session.provider],
              session: sessionName(i18n, session),
            })}
          </span>
        </div>
        <div id={statusId} className="card-l2">
          <span className={cn('card-status', TONE_CLASS[STATUS[kind].tone])}>
            <StatusIcon kind={kind} lastKnown={lastKnown} />
            <span>{label}</span>
            {lastKnown && <span className="sr-only">{t('status.srLastKnown')}</span>}
          </span>
          <span className="card-time tnum" title={time.title}>
            · {time.text}
          </span>
        </div>
        {session.agents.length > 0 && !lastKnown && (
          <AgentList session={session} running={kind !== 'stopped' && kind !== 'quiet'} />
        )}
      </div>
      <div className="card-acts">
        {unread > 0 && noteTone && (
          <span className={cn('noted', `paper-${noteTone}`)}>
            <span className="slipicon" aria-hidden="true" />
            {t('card.unread', { count: unread })}
          </span>
        )}
        {session.workspace !== null && (
          <IconButton
            icon={FolderOpen}
            size="sm"
            label={t('card.openFolder', { title })}
            onClick={() => void actions.openFolder(ref)}
          />
        )}
        <Menu label={t('card.options', { title })} items={menu} />
      </div>
    </article>
  );
}
