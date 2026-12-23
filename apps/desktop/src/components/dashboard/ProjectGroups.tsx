import { useId, useState } from 'react';
import { ChevronRight } from 'lucide-react';

import type { SessionView } from '../../api/types';
import { useI18n } from '../../i18n';
import { cn } from '../../lib/cn';
import type { PaperTone } from '../../lib/paper';
import { isCurrent, sessionKey, sessionStatus, type ProjectGroup } from '../../lib/sessions';
import { Icon } from '../ui';
import type { SessionActions } from './actions';
import { SessionCard } from './SessionCard';
import type { OpenSession } from './types';

export interface ListContext {
  now: number;
  selectedKey: string | null;
  noteTones: ReadonlyMap<string, PaperTone>;
  onOpen: OpenSession;
  onRename: (session: SessionView) => void;
  onHide?: (session: SessionView) => void;
  onForget?: (session: SessionView) => void;
  actions: SessionActions;
}

/** Waiting for the user right now: the card gets the amber P1 frame (§6.2). */
function isP1(session: SessionView, now: number): boolean {
  if (!isCurrent(session)) return false;
  const kind = sessionStatus(session, now);
  return kind === 'permission' || kind === 'question' || kind === 'attention';
}

export function SessionList({
  sessions,
  context,
  label,
}: {
  sessions: readonly SessionView[];
  context: ListContext;
  label?: string;
}) {
  return (
    <ul className="list" aria-label={label}>
      {sessions.map((session) => {
        const key = sessionKey(session);
        return (
          <li key={key}>
            <SessionCard
              session={session}
              now={context.now}
              p1={isP1(session, context.now)}
              selected={context.selectedKey === key}
              noteTone={context.noteTones.get(key)}
              onOpen={context.onOpen}
              onRename={context.onRename}
              actions={context.actions}
              {...(context.onHide ? { onHide: context.onHide } : {})}
              {...(context.onForget ? { onForget: context.onForget } : {})}
            />
          </li>
        );
      })}
    </ul>
  );
}

function Group({
  group,
  open,
  onToggle,
  context,
}: {
  group: ProjectGroup;
  open: boolean;
  onToggle: () => void;
  context: ListContext;
}) {
  const panelId = useId();
  return (
    <section className="pgroup" aria-label={group.title}>
      <h3 className="pgroup-h">
        <button
          type="button"
          className="pgroup-head"
          aria-expanded={open}
          aria-controls={panelId}
          onClick={onToggle}
        >
          <Icon icon={ChevronRight} size={16} className="others-chevron" />
          <span className={cn('pgroup-title', group.unnamed && 'card-unnamed')}>{group.title}</span>
          <span className="sec-count tnum">{group.sessions.length}</span>
        </button>
      </h3>
      <div id={panelId} hidden={!open}>
        <SessionList sessions={group.sessions} context={context} />
      </div>
    </section>
  );
}

/** Sessions by project, each project folded on its own. Every group starts open. */
export function ProjectGroups({
  groups,
  context,
}: {
  groups: readonly ProjectGroup[];
  context: ListContext;
}) {
  const { t } = useI18n();
  // Folded groups by key, so a group keeps its state while sessions come and go.
  const [folded, setFolded] = useState<ReadonlySet<string>>(new Set());
  const toggle = (key: string) =>
    setFolded((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  return (
    <div className="pgroups" aria-label={t('dash.groupsLabel')} role="group">
      {groups.map((group) => (
        <Group
          key={group.key}
          group={group}
          open={!folded.has(group.key)}
          onToggle={() => toggle(group.key)}
          context={context}
        />
      ))}
    </div>
  );
}
