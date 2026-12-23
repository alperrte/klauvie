import { useCallback, useId, useMemo, useState } from 'react';
import { ChevronRight } from 'lucide-react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { DashboardView, SectionKind, SessionView, UsageView } from '../../api/types';
import { useI18n } from '../../i18n';
import {
  byUrgency,
  currentSessions,
  historySessions,
  projectGroups,
  providerTotals,
  refOf,
  sessionIndex,
} from '../../lib/sessions';
import { Button, EmptyState, Icon, useToast } from '../ui';
import { Desk } from './Desk';
import { PlanLimits } from './PlanLimits';
import { ProjectGroups, SessionList, type ListContext } from './ProjectGroups';
import { RenameDialog } from './RenameDialog';
import type { OpenSession } from './types';
import { useListContext } from './useListContext';

/** Sections whose next window adds sessions to the Sessions screen. */
const LIVE_SECTIONS: readonly SectionKind[] = ['waiting', 'review', 'activity'];

export interface DashboardProps {
  view: DashboardView;
  /** Plan limits, or null while none have been read. */
  usage?: UsageView | null;
  now: number;
  selectedKey: string | null;
  onOpen: OpenSession;
  /** Asks for the next window of each section, in order. */
  onShowMore: (sections: readonly SectionKind[]) => void;
  /** Clears the provider filter (§10.5). */
  onClearFilter: () => void;
  onIntegrations: () => void;
  onHistory: () => void;
}

/** Sessions of the previous run that sent nothing since the restart: folded by default. */
function LastKnown({
  view,
  context,
  onShowMore,
}: {
  view: DashboardView;
  context: ListContext;
  onShowMore: DashboardProps['onShowMore'];
}) {
  const { t } = useI18n();
  const panelId = useId();
  const [open, setOpen] = useState(false);
  const section = view.sections.lastKnown;
  const heading = t('dash.lastKnown.heading');
  return (
    <section className="sec" aria-label={heading}>
      <h2 className="pgroup-h">
        <button
          type="button"
          className="others"
          aria-expanded={open}
          aria-controls={panelId}
          onClick={() => setOpen((value) => !value)}
        >
          <Icon icon={ChevronRight} size={16} className="others-chevron" />
          {heading}
          <span className="sec-count tnum">{section.total}</span>
        </button>
      </h2>
      <div id={panelId} hidden={!open}>
        <p className="sec-desc">{t('dash.lastKnown.description')}</p>
        <SessionList sessions={section.sessions} context={context} label={heading} />
        {section.more && (
          <Button
            size="sm"
            variant="ghost"
            className="sec-more"
            onClick={() => onShowMore(['lastKnown'])}
          >
            {t('common.showMore')}
          </Button>
        )}
      </div>
    </section>
  );
}

/**
 * Sessions screen (KL-014G.2 §14–§20): Vie's desk, the plan limits, the open sessions by project, and the sessions
 * of the previous run apart from them. Finished sessions live on the history screen.
 */
export function Dashboard({
  view,
  usage = null,
  now,
  selectedKey,
  onOpen,
  onShowMore,
  onClearFilter,
  onIntegrations,
  onHistory,
}: DashboardProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const sessions = useMemo(() => sessionIndex(view), [view]);
  const hide = useCallback(
    async (session: SessionView) => {
      try {
        await api.hideSession(refOf(session));
        show(i18n.t('toast.hidden'));
      } catch (error) {
        show(errorMessage(i18n, toAppError(error)));
      }
    },
    [i18n, show],
  );
  const onHide = useCallback((session: SessionView) => void hide(session), [hide]);
  const { context, renaming, stopRenaming } = useListContext(view, now, selectedKey, onOpen, {
    onHide,
  });
  const groups = useMemo(
    () => projectGroups(i18n, currentSessions(view).sort(byUrgency(now))),
    [i18n, view, now],
  );
  const desk = (
    <>
      <Desk view={view} sessions={sessions} now={now} onOpen={onOpen} />
      {usage && (
        <PlanLimits
          usage={usage}
          provider={view.provider}
          now={now}
          onIntegrations={onIntegrations}
        />
      )}
    </>
  );

  // §10.3: no session from any provider yet.
  if (providerTotals(view.sessionCounts).all === 0) {
    return (
      <>
        {desk}
        <EmptyState
          title={t('dash.empty.title')}
          action={
            <Button size="sm" onClick={onIntegrations}>
              {t('dash.empty.action')}
            </Button>
          }
        >
          {t('dash.empty.body')}
        </EmptyState>
      </>
    );
  }

  const more = LIVE_SECTIONS.filter((kind) => view.sections[kind].more);
  const lastKnown = view.sections.lastKnown.total > 0;
  const current = groups.reduce((sum, group) => sum + group.sessions.length, 0);
  const idle = () => {
    if (view.provider !== 'all') {
      return (
        <EmptyState
          title={t('dash.filtered.title')}
          action={
            <Button size="sm" onClick={onClearFilter}>
              {t('common.clearFilter')}
            </Button>
          }
        />
      );
    }
    return (
      <EmptyState
        title={t('dash.idle.title')}
        action={
          historySessions(view).length > 0 ? (
            <Button size="sm" onClick={onHistory}>
              {t('dash.idle.action')}
            </Button>
          ) : undefined
        }
      >
        {t('dash.idle.body')}
      </EmptyState>
    );
  };

  return (
    <>
      {desk}
      {current === 0 ? (
        idle()
      ) : (
        <section className="sec" aria-label={t('dash.current.heading')}>
          <h2 className="sec-head">
            {t('dash.current.heading')}
            <span className="sec-count tnum">{current}</span>
          </h2>
          <ProjectGroups groups={groups} context={context} />
          {more.length > 0 && (
            <Button size="sm" variant="ghost" className="sec-more" onClick={() => onShowMore(more)}>
              {t('common.showMore')}
            </Button>
          )}
        </section>
      )}
      {lastKnown && <LastKnown view={view} context={context} onShowMore={onShowMore} />}
      {renaming && <RenameDialog session={renaming} onClose={stopRenaming} />}
    </>
  );
}
