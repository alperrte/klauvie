import { useCallback, useMemo, useState } from 'react';
import { Search, Trash2, X } from 'lucide-react';

import { api, errorMessage, toAppError } from '../../api/client';
import type { DashboardView, ForgetTarget, SectionKind, SessionView } from '../../api/types';
import { useI18n } from '../../i18n';
import {
  historySessions,
  matchesSearch,
  projectGroups,
  refOf,
  sessionName,
} from '../../lib/sessions';
import { ProjectGroups } from '../dashboard/ProjectGroups';
import { RenameDialog } from '../dashboard/RenameDialog';
import type { OpenSession } from '../dashboard/types';
import { useListContext } from '../dashboard/useListContext';
import { Button, ConfirmDialog, EmptyState, IconButton, PROVIDER_NAME, useToast } from '../ui';

export interface HistoryProps {
  view: DashboardView;
  now: number;
  selectedKey: string | null;
  onOpen: OpenSession;
  onShowMore: (sections: readonly SectionKind[]) => void;
}

/** A pending permanent delete, waiting for the user's confirmation. */
type Pending = { kind: 'session'; session: SessionView } | { kind: 'history' };

/**
 * Session history (KL-014G.2 §17): finished sessions and earlier ones of unknown state, searchable
 * and grouped by project. Clearing here deletes for good, after a confirmation; sessions open now
 * are never deleted.
 */
export function History({ view, now, selectedKey, onOpen, onShowMore }: HistoryProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { show } = useToast();
  const [query, setQuery] = useState('');
  const [pending, setPending] = useState<Pending | null>(null);
  const [busy, setBusy] = useState(false);
  const onForget = useCallback(
    (session: SessionView) => setPending({ kind: 'session', session }),
    [],
  );
  const { context, renaming, stopRenaming } = useListContext(view, now, selectedKey, onOpen, {
    onForget,
  });

  const all = useMemo(
    () => historySessions(view).sort((a, b) => b.lastSeenAt - a.lastSeenAt),
    [view],
  );
  const groups = useMemo(
    () =>
      projectGroups(
        i18n,
        all.filter((session) =>
          matchesSearch(i18n, session, PROVIDER_NAME[session.provider], query),
        ),
      ),
    [i18n, all, query],
  );

  const forget = async (target: ForgetTarget) => {
    setBusy(true);
    try {
      const outcome = await api.forgetSessions(target);
      if (!outcome.complete) show(t('history.toast.partial'));
      else if (outcome.affected === 0) show(t('history.toast.kept'));
      else show(t('history.toast.deleted', { count: outcome.affected }));
    } catch (error) {
      show(errorMessage(i18n, toAppError(error)));
    } finally {
      setBusy(false);
      setPending(null);
    }
  };

  const confirm = () => {
    if (!pending) return;
    void forget(
      pending.kind === 'history'
        ? { kind: 'history' }
        : { kind: 'session', session: refOf(pending.session) },
    );
  };

  const shown = groups.reduce((sum, group) => sum + group.sessions.length, 0);

  const body = () => {
    if (all.length === 0) {
      return <EmptyState title={t('history.empty.title')}>{t('history.empty.body')}</EmptyState>;
    }
    if (shown === 0) {
      return (
        <EmptyState
          title={t('history.noMatch')}
          action={
            <Button size="sm" onClick={() => setQuery('')}>
              {t('history.search.clear')}
            </Button>
          }
        />
      );
    }
    return <ProjectGroups groups={groups} context={context} />;
  };

  return (
    <div className="history">
      <div className="history-bar">
        <div className="csearch">
          <Search size={16} aria-hidden="true" className="csearch-icon" />
          <input
            type="search"
            className="csearch-input"
            value={query}
            maxLength={64}
            placeholder={t('history.search.placeholder')}
            aria-label={t('history.search.label')}
            onChange={(event) => setQuery(event.currentTarget.value)}
          />
          {query !== '' && (
            <IconButton
              size="sm"
              icon={X}
              label={t('history.search.clear')}
              className="csearch-clear"
              onClick={() => setQuery('')}
            />
          )}
        </div>
        <Button
          size="sm"
          variant="ghost"
          icon={Trash2}
          disabled={all.length === 0 || busy}
          onClick={() => setPending({ kind: 'history' })}
        >
          {t('history.clearAll')}
        </Button>
      </div>
      <p className="sec-desc">{t('history.description')}</p>
      {body()}
      {view.sections.other.more && (
        <Button
          size="sm"
          variant="ghost"
          className="sec-more"
          onClick={() => onShowMore(['other'])}
        >
          {t('common.showMore')}
        </Button>
      )}
      {pending && (
        <ConfirmDialog
          title={
            pending.kind === 'history'
              ? t('history.confirmAll.title')
              : t('history.confirmOne.title', { name: sessionName(i18n, pending.session) })
          }
          confirmLabel={
            pending.kind === 'history' ? t('history.clearAll') : t('history.confirmOne.action')
          }
          destructive
          busy={busy}
          onConfirm={confirm}
          onCancel={() => setPending(null)}
        >
          {pending.kind === 'history' ? t('history.confirmAll.body') : t('history.confirmOne.body')}
        </ConfirmDialog>
      )}
      {renaming && <RenameDialog session={renaming} onClose={stopRenaming} />}
    </div>
  );
}
