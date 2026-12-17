import {
  BellOff,
  CheckCheck,
  Eraser,
  Layers,
  Mail,
  MailOpen,
  Search,
  Trash2,
  X,
  type LucideIcon,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';

import { errorMessage, toAppError } from '../../api/client';
import type {
  CenterKind,
  CenterStatus,
  ChangeAction,
  ChangeOutcome,
  ChangeTarget,
  ProviderFilter,
  Receipt,
  Revision,
} from '../../api/types';
import { useCenter } from '../../api/useCenter';
import { useI18n, type MessageKey } from '../../i18n';
import {
  CENTER_KINDS,
  CENTER_STATUSES,
  DATE_PRESETS,
  DEFAULT_FILTERS,
  groupByDay,
  isNarrowed,
  wholeHistory,
  type CenterFilters,
  type DatePreset,
} from '../../lib/center';
import { sessionKey } from '../../lib/sessions';
import type { OpenSession } from '../dashboard/types';
import {
  Button,
  ConfirmDialog,
  EmptyState,
  IconButton,
  Menu,
  ProviderMark,
  SegmentedNav,
  Select,
  SkeletonList,
  useToast,
  type MenuItem,
  type SegmentItem,
  type SelectOption,
} from '../ui';
import { useVieSettings } from '../../vie/settings';
import { NotificationRow } from './NotificationRow';

const SEARCH_DEBOUNCE_MS = 250;
const ALL = '*';

const TAB_ICON: Record<CenterStatus, LucideIcon> = {
  all: Layers,
  unread: Mail,
  read: MailOpen,
  dismissed: BellOff,
};
const TAB_LABEL = {
  all: 'center.tab.all',
  unread: 'center.tab.unread',
  read: 'center.tab.read',
  dismissed: 'center.tab.dismissed',
} as const satisfies Record<CenterStatus, MessageKey>;
const DATE_LABEL = {
  any: 'center.date.any',
  today: 'center.date.today',
  yesterday: 'center.date.yesterday',
  week: 'center.date.week',
  month: 'center.date.month',
} as const satisfies Record<DatePreset, MessageKey>;
const KIND_LABEL = {
  question: 'kind.question',
  permission: 'kind.permission',
  otherAttention: 'kind.attention',
  readyToReview: 'kind.review',
} as const satisfies Record<CenterKind, MessageKey>;
const EMPTY_KEY: Record<CenterStatus, 'none' | 'unread' | 'read' | 'dismissed'> = {
  all: 'none',
  unread: 'unread',
  read: 'read',
  dismissed: 'dismissed',
};

/** What a bulk change is called in its confirmation: the three whole-history actions have their own words. */
type Headline = ChangeAction | 'markAllRead' | 'clearRead' | 'clearAll';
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
  clearRead: 'center.confirm.clearRead.title',
  clearAll: 'center.confirm.clearAll.title',
} as const satisfies Record<Headline, MessageKey>;
const CONFIRM_ACTION = {
  markRead: 'center.confirm.markRead.action',
  markUnread: 'center.confirm.markUnread.action',
  dismiss: 'center.confirm.dismiss.action',
  delete: 'center.confirm.delete.action',
  markAllRead: 'center.confirm.markAllRead.action',
  clearRead: 'center.confirm.clearRead.action',
  clearAll: 'center.confirm.clearAll.action',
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
   * so the same notification can be asked for again. Filters reset, the row opens and is marked.
   */
  focus?: FocusRequest | null;
}

export interface FocusRequest {
  receipt: Receipt;
  count: number;
}

/** A notification being looked for: waits for a read newer than `since`, growing the window a few times. */
interface Wanted {
  receipt: Receipt;
  since: number;
  grown: number;
}

const FLASH_MS = 3200;
const MAX_GROWS = 4;

/**
 * Notification centre (KL-011): the stored history, filtered and read a window at a time.
 * Changes (read, dismiss, delete) never touch sessions, agent states, trust or hooks; the backend
 * enforces that, this screen only says clearly which notifications each action covers.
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
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  // ---- bring one notification forward (the user opened its desktop popup)

  const root = useRef<HTMLDivElement>(null);
  const [wanted, setWanted] = useState<Wanted | null>(null);
  const [flashed, setFlashed] = useState<Receipt | null>(null);
  const [seen, setSeen] = useState<FocusRequest | null>(null);
  const [gone, setGone] = useState(0);
  const { reload, grow } = center;

  // A new request resets what could hide the row (search, filters, selection) and asks for a
  // fresh read. State is adjusted while rendering, so no frame shows the old filters.
  if (focus !== seen) {
    setSeen(focus);
    if (focus !== null) {
      setText('');
      setFilters(DEFAULT_FILTERS);
      setSelected(new Set());
      setMatchingFor(null);
      setWanted({ receipt: focus.receipt, since: center.loads, grown: 0 });
      reload();
    }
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
  const clearFilters = () => {
    window.clearTimeout(timer.current);
    setText('');
    setFilters((current) => ({ ...DEFAULT_FILTERS, status: current.status }));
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

  const counts = view?.counts;
  const tabCount: Record<CenterStatus, number> = {
    all: counts ? counts.unread + counts.read + counts.dismissed : 0,
    unread: counts?.unread ?? 0,
    read: counts?.read ?? 0,
    dismissed: counts?.dismissed ?? 0,
  };
  const tabs: SegmentItem<CenterStatus>[] = CENTER_STATUSES.map((status) => ({
    value: status,
    label: t(TAB_LABEL[status]),
    shortLabel: t(TAB_LABEL[status]),
    icon: TAB_ICON[status],
    accent: status === 'unread' ? 'warning' : 'secondary',
    count: tabCount[status],
    highlightCount: status === 'unread',
  }));

  const providerOptions: SelectOption<ProviderFilter>[] = [
    {
      value: 'all',
      label: t('header.allProviders'),
      leading: (
        <span className="pmark-pair">
          <ProviderMark provider="claude" size={20} />
          <ProviderMark provider="codex" size={20} />
        </span>
      ),
      separatorAfter: true,
    },
    {
      value: 'claude',
      label: 'Claude Code',
      leading: <ProviderMark provider="claude" size={20} />,
    },
    { value: 'codex', label: 'Codex', leading: <ProviderMark provider="codex" size={20} /> },
  ];
  const projectOptions: SelectOption[] = useMemo(() => {
    const list = view?.projects ?? [];
    const options: SelectOption[] = [
      { value: ALL, label: t('center.filter.allProjects'), separatorAfter: list.length > 0 },
      ...list.map((project) => ({
        value: `p:${project.name}`,
        label: project.name,
        count: project.count,
      })),
    ];
    // The chosen project stays selectable even when no notification names it any more.
    if (filters.project !== null && !list.some((project) => project.name === filters.project)) {
      options.push({ value: `p:${filters.project}`, label: filters.project });
    }
    return options;
  }, [view, filters.project, t]);
  const kindOptions: SelectOption[] = [
    { value: ALL, label: t('center.filter.allKinds'), separatorAfter: true },
    ...CENTER_KINDS.map((kind) => ({ value: kind, label: t(KIND_LABEL[kind]) })),
  ];
  const dateOptions: SelectOption[] = DATE_PRESETS.map((preset) => ({
    value: preset,
    label: t(DATE_LABEL[preset]),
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

  const history = (headline: 'markAllRead' | 'clearRead' | 'clearAll') => {
    if (view === null || view.through === null) return;
    const { totals } = view;
    const spec = {
      markAllRead: { action: 'markRead', status: 'unread', count: totals.unread },
      clearRead: { action: 'delete', status: 'read', count: totals.read },
      clearAll: {
        action: 'delete',
        status: 'all',
        count: totals.unread + totals.read + totals.dismissed,
      },
    } as const satisfies Record<
      string,
      { action: ChangeAction; status: CenterStatus; count: number }
    >;
    const { action, status, count } = spec[headline];
    if (count === 0) {
      show(t('center.toast.none'));
      return;
    }
    setPending({
      action,
      headline,
      target: { kind: 'matching', filter: wholeHistory(status), through: view.through },
      count,
      scope: 'history',
    });
  };

  const manage: MenuItem[] = [
    {
      id: 'markAllRead',
      label: t('center.manage.markAllRead'),
      icon: CheckCheck,
      onSelect: () => history('markAllRead'),
    },
    {
      id: 'clearRead',
      label: t('center.manage.clearRead'),
      icon: Eraser,
      onSelect: () => history('clearRead'),
    },
    {
      id: 'clearAll',
      label: t('center.manage.clearAll'),
      icon: Trash2,
      onSelect: () => history('clearAll'),
    },
  ];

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
    const key = narrowed ? 'filtered' : EMPTY_KEY[filters.status];
    body = (
      <EmptyState
        title={t(`center.empty.${key}.title`, { nickname })}
        action={
          narrowed ? (
            <Button size="sm" onClick={clearFilters}>
              {t('center.filter.clear')}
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
                  onCheck={check}
                  onToggle={toggleBody}
                  onOpen={onOpen}
                  onAct={rowAct}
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

  const dismissedTab = filters.status === 'dismissed';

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
        <Menu label={t('center.manage')} items={manage} />
      </div>

      <SegmentedNav
        items={tabs}
        value={filters.status}
        onChange={(status) => update({ status })}
        label={t('center.tabs')}
        formatCount={(count) => t('count.notifications', { count })}
        className="center-tabs"
      />

      <div className="cfilters" role="group" aria-label={t('center.filters')}>
        <Select
          label={t('center.filter.provider')}
          options={providerOptions}
          value={filters.provider}
          onChange={(provider) => update({ provider })}
        />
        <Select
          label={t('center.filter.project')}
          options={projectOptions}
          value={filters.project === null ? ALL : `p:${filters.project}`}
          onChange={(value) => update({ project: value === ALL ? null : value.slice(2) })}
        />
        <Select
          label={t('center.filter.kind')}
          options={kindOptions}
          value={filters.kind ?? ALL}
          onChange={(value) => update({ kind: value === ALL ? null : (value as CenterKind) })}
        />
        <Select
          label={t('center.filter.date')}
          options={dateOptions}
          value={filters.date}
          onChange={(date) => update({ date: date as DatePreset })}
        />
        {narrowed && (
          <Button variant="ghost" size="sm" icon={X} onClick={clearFilters}>
            {t('center.filter.clear')}
          </Button>
        )}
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
              {!dismissedTab && (
                <>
                  <Button
                    size="sm"
                    icon={MailOpen}
                    disabled={working || loading}
                    onClick={() => bulk('markRead')}
                  >
                    {t('center.act.markRead')}
                  </Button>
                  <Button
                    size="sm"
                    icon={Mail}
                    disabled={working || loading}
                    onClick={() => bulk('markUnread')}
                  >
                    {t('center.act.markUnread')}
                  </Button>
                  <Button
                    size="sm"
                    icon={BellOff}
                    disabled={working || loading}
                    onClick={() => bulk('dismiss')}
                  >
                    {t('center.act.dismiss')}
                  </Button>
                </>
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
          {pending.headline === 'clearRead' && <p>{t('center.confirm.clearRead.note')}</p>}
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
