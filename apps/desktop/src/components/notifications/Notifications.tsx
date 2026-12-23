import {
  CheckCheck,
  History,
  Inbox,
  Mail,
  MailOpen,
  Search,
  Trash2,
  X,
  type LucideIcon,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';

import { api, errorMessage, toAppError } from '../../api/client';
import type {
  AppError,
  CenterItem,
  ChangeAction,
  ChangeOutcome,
  ChangeTarget,
  Receipt,
  Revision,
} from '../../api/types';
import { useCenter } from '../../api/useCenter';
import { useI18n, type MessageKey } from '../../i18n';
import {
  CENTER_TABS,
  DEFAULT_FILTERS,
  groupByDay,
  isNarrowed,
  tabCount,
  wholeHistory,
  type CenterFilters,
  type CenterTab,
} from '../../lib/center';
import { sessionKey } from '../../lib/sessions';
import type { OpenSession } from '../dashboard/types';
import {
  Button,
  ConfirmDialog,
  EmptyState,
  IconButton,
  SegmentedNav,
  SkeletonList,
  useToast,
  type SegmentItem,
} from '../ui';
import { useVieSettings } from '../../vie/settings';
import { NotificationRow } from './NotificationRow';

const SEARCH_DEBOUNCE_MS = 250;

const TAB_ICON: Record<CenterTab, LucideIcon> = { unread: Inbox, earlier: History };
const TAB_LABEL = {
  unread: 'center.tab.new',
  earlier: 'center.tab.earlier',
} as const satisfies Record<CenterTab, MessageKey>;

/**
 * What a change is called in its confirmation: the two whole-tab actions have their own words.
 * Dismissing is not offered here any more; old dismissed notifications simply live in "Earlier".
 */
type Headline = ChangeAction | 'markAllRead' | 'clearHistory';
type Scope = 'selection' | 'filtered' | 'history';

interface Pending {
  action: ChangeAction;
  headline: Headline;
  target: ChangeTarget;
  count: number;
  scope: Scope;
}

const CONFIRM_TITLE = {
  markRead: 'center.confirm.markRead.title',
  markUnread: 'center.confirm.markUnread.title',
  dismiss: 'center.confirm.dismiss.title',
  delete: 'center.confirm.delete.title',
  markAllRead: 'center.confirm.markAllRead.title',
  clearHistory: 'center.confirm.clearHistory.title',
} as const satisfies Record<Headline, MessageKey>;
const CONFIRM_ACTION = {
  markRead: 'center.confirm.markRead.action',
  markUnread: 'center.confirm.markUnread.action',
  dismiss: 'center.confirm.dismiss.action',
  delete: 'center.confirm.delete.action',
  markAllRead: 'center.confirm.markAllRead.action',
  clearHistory: 'center.confirm.clearHistory.action',
} as const satisfies Record<Headline, MessageKey>;
const CONFIRM_SCOPE = {
  selection: 'center.confirm.scope.selection',
  filtered: 'center.confirm.scope.filtered',
  history: 'center.confirm.scope.history',
} as const satisfies Record<Scope, MessageKey>;
const TOAST = {
  markRead: 'center.toast.markRead',
  markUnread: 'center.toast.markUnread',
  dismiss: 'center.toast.dismiss',
  delete: 'center.toast.delete',
} as const satisfies Record<ChangeAction, MessageKey>;

export interface NotificationsProps {
  /** The dashboard's revision: any stored change reloads the list. */
  revision: Revision | undefined;
  now: number;
  /** The session open in the detail panel, to mark its rows. */
  selectedKey: string | null;
  onOpen: OpenSession;
  /** Tells the shell the stored notifications changed, so the counters and Vie's notes follow. */
  onChanged: () => void;
  /**
   * A notification to bring forward (the user opened its desktop popup). Grows on every request,
   * so the same notification can be asked for again. The search resets, the row opens and is
   * marked. Opening the popup already marked it read, so it is looked for under "Earlier" first.
   */
  focus?: FocusRequest | null;
}

export interface FocusRequest {
  receipt: Receipt;
  count: number;
}

/**
 * A notification being looked for: waits for a read newer than `since`, growing the window a few
 * times. If "Earlier" does not hold it (the read mark failed to save), "New" is tried once.
 */
interface Wanted {
  receipt: Receipt;
  tab: CenterTab;
  since: number;
  grown: number;
}

/** The last "Go to session" of the list: still looking, or why it was not shown. */
interface Going {
  receipt: Receipt;
  failed: AppError | null;
}

const FLASH_MS = 3200;
const MAX_GROWS = 4;

/**
 * Notification centre (KL-011, KL-014G.2): "New" and "Earlier" with a search, read a window at a
 * time. Changes (read, unread, delete) never touch sessions, agent states, trust or hooks; the
 * backend enforces that, this screen only says clearly which notifications each action covers.
 */
export function Notifications({
  revision,
  now,
  selectedKey,
  onOpen,
  onChanged,
  focus = null,
}: NotificationsProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const { nickname } = useVieSettings();
  const { show } = useToast();
  const [filters, setFilters] = useState<CenterFilters>(DEFAULT_FILTERS);
  const [text, setText] = useState('');
  const center = useCenter(filters, revision);
  const { view, input, error, busy: loading } = center;
  const [selected, setSelected] = useState<ReadonlySet<Receipt>>(new Set());
  const [matchingFor, setMatchingFor] = useState<CenterFilters | null>(null);
  const [expanded, setExpanded] = useState<ReadonlySet<Receipt>>(new Set());
  const [pending, setPending] = useState<Pending | null>(null);
  const [working, setWorking] = useState(false);
  const [going, setGoing] = useState<Going | null>(null);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  // ---- bring one notification forward (the user opened its desktop popup)

  const root = useRef<HTMLDivElement>(null);
  const [wanted, setWanted] = useState<Wanted | null>(null);
  const [flashed, setFlashed] = useState<Receipt | null>(null);
  const [seen, setSeen] = useState<FocusRequest | null>(null);
  const [gone, setGone] = useState(0);
  const { reload, grow, change } = center;

  const seek = (receipt: Receipt, tab: CenterTab) => {
    setText('');
    setFilters({ status: tab, search: '' });
    setSelected(new Set());
    setMatchingFor(null);
    setWanted({ receipt, tab, since: center.loads, grown: 0 });
    reload();
  };

  // A new request resets what could hide the row (search, tab, selection) and asks for a fresh
  // read. State is adjusted while rendering, so no frame shows the old filters.
  if (focus !== seen) {
    setSeen(focus);
    if (focus !== null) seek(focus.receipt, 'earlier');
  }

  // Only a read that finished after the request can say whether the row exists.
  if (wanted !== null) {
    if (error) {
      setWanted(null);
    } else if (view !== null && !loading && center.loads > wanted.since) {
      const { receipt } = wanted;
      if (view.items.some((item) => item.notification.receipt === receipt)) {
        setExpanded((current) => new Set(current).add(receipt));
        setFlashed(receipt);
        setWanted(null);
      } else if (view.more && view.canGrow && wanted.grown < MAX_GROWS) {
        setWanted({ ...wanted, since: center.loads, grown: wanted.grown + 1 });
        grow();
      } else if (wanted.tab === 'earlier') {
        seek(receipt, 'unread');
      } else {
        setWanted(null);
        setGone((count) => count + 1);
      }
    }
  }

  useEffect(() => {
    window.clearTimeout(timer.current);
  }, [focus]);

  useEffect(() => {
    if (gone > 0) show(t('center.focus.gone'));
    // The message is shown once per miss; a language change must not repeat it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [gone]);

  useEffect(() => {
    if (flashed === null) return;
    // Instant scroll: nothing moves for people who asked for less motion.
    const row = root.current?.querySelector<HTMLElement>(`[data-receipt="${flashed}"]`);
    row?.scrollIntoView({ block: 'center' });
    row?.focus({ preventScroll: true });
    const done = window.setTimeout(() => setFlashed(null), FLASH_MS);
    return () => window.clearTimeout(done);
  }, [flashed]);

  const update = useCallback((patch: Partial<CenterFilters>) => {
    setFilters((current) => ({ ...current, ...patch }));
  }, []);

  const onSearch = (value: string) => {
    setText(value);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => update({ search: value }), SEARCH_DEBOUNCE_MS);
  };
  const clearSearch = () => {
    window.clearTimeout(timer.current);
    setText('');
    update({ search: '' });
  };

  const items = useMemo(() => view?.items ?? [], [view]);
  // Selection is only ever the rows on screen: a row that left the list is no longer selected.
  const chosen = useMemo(
    () => items.filter((item) => selected.has(item.notification.receipt)),
    [items, selected],
  );
  const matching = matchingFor === filters && view !== null && !loading;
  const selectedCount = matching ? (view?.total ?? 0) : chosen.length;
  const allShown = items.length > 0 && chosen.length === items.length;
  const groups = useMemo(() => groupByDay(i18n, items, now), [i18n, items, now]);

  const tabs: SegmentItem<CenterTab>[] = CENTER_TABS.map((tab) => ({
    value: tab,
    label: t(TAB_LABEL[tab]),
    shortLabel: t(TAB_LABEL[tab]),
    icon: TAB_ICON[tab],
    accent: tab === 'unread' ? 'warning' : 'secondary',
    count: view ? tabCount(view.counts, tab) : 0,
    highlightCount: tab === 'unread',
  }));

  // ---- selection

  const check = useCallback((receipt: Receipt, on: boolean) => {
    setSelected((current) => {
      const next = new Set(current);
      if (on) next.add(receipt);
      else next.delete(receipt);
      return next;
    });
    setMatchingFor(null);
  }, []);
  const checkAll = (on: boolean) => {
    setSelected(on ? new Set(items.map((item) => item.notification.receipt)) : new Set());
    setMatchingFor(null);
  };
  const clearSelection = () => {
    setSelected(new Set());
    setMatchingFor(null);
  };
  const toggleBody = useCallback((receipt: Receipt) => {
    setExpanded((current) => {
      const next = new Set(current);
      if (!next.delete(receipt)) next.add(receipt);
      return next;
    });
  }, []);

  // ---- changes

  const run = async (request: Pending) => {
    setWorking(true);
    let outcome: ChangeOutcome | null = null;
    try {
      outcome = await center.change({ action: request.action, target: request.target });
    } catch (thrown) {
      show(errorMessage(i18n, toAppError(thrown)));
    } finally {
      setWorking(false);
      setPending(null);
    }
    if (outcome === null) return;
    clearSelection();
    if (outcome.affected === 0) show(t('center.toast.none'));
    else if (!outcome.complete) show(t('center.toast.partial', { count: outcome.affected }));
    else show(t(TOAST[request.action], { count: outcome.affected }));
    onChanged();
  };

  /** Everything delete touches asks first; so does anything that reaches past what is selected. */
  const request = (next: Pending) => {
    if (next.action === 'delete' || next.scope !== 'selection') setPending(next);
    else void run(next);
  };

  const rowAct = useCallback(
    (action: ChangeAction, receipt: Receipt) => {
      const next: Pending = {
        action,
        headline: action,
        target: { kind: 'receipts', receipts: [receipt] },
        count: 1,
        scope: 'selection',
      };
      if (action === 'delete') setPending(next);
      else void run(next);
    },
    // `run` closes over stable setters and the hook's change; rows only need a stable handle.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [center.change, onChanged, show, i18n],
  );

  /**
   * Goes to exactly the session the notification was stored for. The backend proves the window and
   * the conversation, or opens nothing. Only a session that was shown makes the notification read.
   */
  const go = useCallback(
    async ({ notification }: CenterItem) => {
      const { receipt, provider, sessionId } = notification;
      setGoing({ receipt, failed: null });
      try {
        await api.openSession({ provider, sessionId });
      } catch (thrown) {
        const failed = toAppError(thrown);
        setGoing({ receipt, failed });
        // The backend no longer lists it: show what it does list.
        if (failed.kind === 'notFound') reload();
        return;
      }
      setGoing(null);
      if (notification.readAt !== null || notification.dismissedAt !== null) return;
      try {
        await change({ action: 'markRead', target: { kind: 'receipts', receipts: [receipt] } });
      } catch (thrown) {
        show(errorMessage(i18n, toAppError(thrown)));
      }
      onChanged();
    },
    [change, reload, onChanged, show, i18n],
  );

  const bulk = (action: ChangeAction) => {
    if (view === null || input === null) return;
    if (matching) {
      if (view.through === null) return;
      request({
        action,
        headline: action,
        target: { kind: 'matching', filter: input, through: view.through },
        count: view.total,
        scope: 'filtered',
      });
      return;
    }
    request({
      action,
      headline: action,
      target: { kind: 'receipts', receipts: chosen.map((item) => item.notification.receipt) },
      count: chosen.length,
      scope: 'selection',
    });
  };

  /** "Mark all as read" covers every unread notification; "Clear history" every earlier one. */
  const history = (headline: 'markAllRead' | 'clearHistory') => {
    if (view === null || view.through === null) return;
    const { totals } = view;
    const spec = {
      markAllRead: { action: 'markRead', tab: 'unread', count: totals.unread },
      clearHistory: { action: 'delete', tab: 'earlier', count: totals.read + totals.dismissed },
    } as const satisfies Record<string, { action: ChangeAction; tab: CenterTab; count: number }>;
    const { action, tab, count } = spec[headline];
    if (count === 0) {
      show(t('center.toast.none'));
      return;
    }
    setPending({
      action,
      headline,
      target: { kind: 'matching', filter: wholeHistory(tab), through: view.through },
      count,
      scope: 'history',
    });
  };

  // ---- body

  const narrowed = isNarrowed(filters);
  let body: ReactNode;
  if (view === null) {
    body = error ? (
      <EmptyState
        title={t('center.loadFailed')}
        action={
          <Button size="sm" onClick={center.reload}>
            {t('common.retry')}
          </Button>
        }
      />
    ) : (
      <SkeletonList count={4} label={t('center.loading')} />
    );
  } else if (items.length === 0) {
    const key = narrowed ? 'filtered' : filters.status;
    body = (
      <EmptyState
        title={t(`center.empty.${key}.title`, { nickname })}
        action={
          narrowed ? (
            <Button size="sm" onClick={clearSearch}>
              {t('center.search.clear')}
            </Button>
          ) : undefined
        }
      >
        {t(`center.empty.${key}.body`)}
      </EmptyState>
    );
  } else {
    body = (
      <div className={loading ? 'cgroups cgroups-busy' : 'cgroups'} aria-busy={loading}>
        {groups.map((group) => (
          <section key={group.day} className="cgroup" aria-label={group.heading}>
            <h2 className="cgroup-head">
              {group.heading}
              <span className="sec-count tnum"> · {i18n.number(group.items.length)}</span>
            </h2>
            <ul className="clist" aria-label={group.heading}>
              {group.items.map((item) => (
                <NotificationRow
                  key={item.notification.receipt}
                  item={item}
                  open={
                    selectedKey ===
                    sessionKey({
                      provider: item.notification.provider,
                      sessionId: item.notification.sessionId,
                    })
                  }
                  checked={matching || selected.has(item.notification.receipt)}
                  flash={flashed === item.notification.receipt}
                  expanded={expanded.has(item.notification.receipt)}
                  busy={working}
                  going={going?.receipt === item.notification.receipt && going.failed === null}
                  goWaits={going !== null && going.failed === null}
                  goFailed={going?.receipt === item.notification.receipt ? going.failed : null}
                  onCheck={check}
                  onToggle={toggleBody}
                  onOpen={onOpen}
                  onAct={rowAct}
                  onGo={go}
                />
              ))}
            </ul>
          </section>
        ))}
        {view.more && view.canGrow && (
          <Button className="cmore" onClick={center.grow} disabled={loading}>
            {t('common.showMore')}
          </Button>
        )}
        {view.more && !view.canGrow && (
          <p className="sec-line">{t('center.capped', { max: items.length })}</p>
        )}
      </div>
    );
  }

  const earlierTab = filters.status === 'earlier';
  const totals = view?.totals;

  return (
    <div className="center" ref={root}>
      <div className="center-bar">
        <div className="csearch">
          <Search size={16} aria-hidden="true" className="csearch-icon" />
          <input
            type="search"
            className="csearch-input"
            value={text}
            maxLength={64}
            placeholder={t('center.search.placeholder')}
            aria-label={t('center.search.label')}
            onChange={(event) => onSearch(event.currentTarget.value)}
          />
          {text !== '' && (
            <IconButton
              size="sm"
              icon={X}
              label={t('center.search.clear')}
              className="csearch-clear"
              onClick={clearSearch}
            />
          )}
        </div>
      </div>

      <SegmentedNav
        items={tabs}
        value={filters.status}
        onChange={(status) => update({ status })}
        label={t('center.tabs')}
        formatCount={(count) => t('count.notifications', { count })}
        className="center-tabs"
      />

      <div className="cactions" role="group" aria-label={t('center.actions')}>
        <Button
          size="sm"
          variant="ghost"
          icon={CheckCheck}
          disabled={working || !totals || totals.unread === 0}
          onClick={() => history('markAllRead')}
        >
          {t('center.markAllRead')}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          icon={Trash2}
          disabled={working || !totals || totals.read + totals.dismissed === 0}
          onClick={() => history('clearHistory')}
        >
          {t('center.clearHistory')}
        </Button>
      </div>

      {view !== null && items.length > 0 && (
        <div className="csummary">
          <label className="csel-all">
            <input
              type="checkbox"
              checked={allShown || matching}
              ref={(element) => {
                if (element) element.indeterminate = !allShown && !matching && chosen.length > 0;
              }}
              onChange={(event) => checkAll(event.currentTarget.checked)}
            />
            <span>{t('center.select.all')}</span>
          </label>
          <p className="sec-line" role="status">
            {view.more
              ? t('center.shown', { shown: items.length, total: view.total })
              : t('center.summary', { count: view.total })}
          </p>
        </div>
      )}

      {selectedCount > 0 && (
        <div className="cbar" role="region" aria-label={t('center.bulk')}>
          <div className="cbar-row">
            <span className="cbar-count tnum" role="status">
              {t('center.select.count', { count: selectedCount })}
            </span>
            <div className="cbar-acts">
              {earlierTab ? (
                <Button
                  size="sm"
                  icon={Mail}
                  disabled={working || loading}
                  onClick={() => bulk('markUnread')}
                >
                  {t('center.act.markUnread')}
                </Button>
              ) : (
                <Button
                  size="sm"
                  icon={MailOpen}
                  disabled={working || loading}
                  onClick={() => bulk('markRead')}
                >
                  {t('center.act.markRead')}
                </Button>
              )}
              <Button
                size="sm"
                icon={Trash2}
                disabled={working || loading}
                onClick={() => bulk('delete')}
              >
                {t('center.act.delete')}
              </Button>
              <Button size="sm" variant="ghost" onClick={clearSelection}>
                {t('center.select.clear')}
              </Button>
            </div>
          </div>
          {view !== null && matching && (
            <p className="cbar-note">
              {t('center.select.matchingOn', { count: view.total })}{' '}
              <button type="button" className="clink" onClick={() => setMatchingFor(null)}>
                {t('center.select.onlyShown')}
              </button>
            </p>
          )}
          {view !== null && !matching && allShown && view.total > items.length && (
            <p className="cbar-note">
              {t('center.select.allShown', { count: items.length })}{' '}
              <button type="button" className="clink" onClick={() => setMatchingFor(filters)}>
                {t('center.select.pickMatching', { total: view.total })}
              </button>
            </p>
          )}
        </div>
      )}

      {body}

      {pending !== null && (
        <ConfirmDialog
          title={t(CONFIRM_TITLE[pending.headline], { count: pending.count })}
          confirmLabel={working ? t('center.confirm.working') : t(CONFIRM_ACTION[pending.headline])}
          destructive={pending.action === 'delete'}
          busy={working}
          onConfirm={() => void run(pending)}
          onCancel={() => setPending(null)}
        >
          <p>{t(CONFIRM_SCOPE[pending.scope])}</p>
          <p>
            {pending.action === 'delete'
              ? t('center.confirm.permanent')
              : t('center.confirm.keeps')}
          </p>
        </ConfirmDialog>
      )}
    </div>
  );
}
