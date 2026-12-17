import { useId, useMemo, useState } from 'react';
import { ChevronRight } from 'lucide-react';

import type { DashboardView, SectionKind, SessionView } from '../../api/types';
import { useI18n, type I18n } from '../../i18n';
import { cn } from '../../lib/cn';
import type { PaperTone } from '../../lib/paper';
import { usePaperTone } from '../../lib/paperTones';
import {
  ALL_ICON,
  SECTION_META,
  SECTION_ORDER,
  bestUnread,
  isUnread,
  providerTotals,
  sectionText,
  sectionTotal,
  sessionIndex,
  sessionKey,
} from '../../lib/sessions';
import { Button, EmptyState, Icon, SegmentedNav, type SegmentItem } from '../ui';
import type { SegmentAccent } from '../ui/SegmentedNav';
import { useSessionActions } from './actions';
import { Desk } from './Desk';
import { RenameDialog } from './RenameDialog';
import { SessionCard } from './SessionCard';
import type { OpenSession, Segment } from './types';

const ACCENT_CLASS: Record<SegmentAccent, string> = {
  primary: 'text-ink-muted',
  warning: 'text-warning',
  review: 'text-review',
  active: 'text-active',
  secondary: 'text-ink-muted',
};

export interface DashboardProps {
  view: DashboardView;
  now: number;
  segment: Segment;
  onSegment: (segment: Segment) => void;
  selectedKey: string | null;
  onOpen: OpenSession;
  onShowMore: (section: SectionKind) => void;
  /** Clears both the segment and the provider filter (§10.5). */
  onClearFilter: () => void;
  onIntegrations: () => void;
}

interface ListContext {
  now: number;
  selectedKey: string | null;
  noteTones: ReadonlyMap<string, PaperTone>;
  onOpen: OpenSession;
  onRename: (session: SessionView) => void;
  actions: ReturnType<typeof useSessionActions>;
}

function SessionList({
  kind,
  sessions,
  context,
  label,
}: {
  kind: SectionKind;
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
              p1={kind === 'waiting'}
              selected={context.selectedKey === key}
              noteTone={context.noteTones.get(key)}
              onOpen={context.onOpen}
              onRename={context.onRename}
              actions={context.actions}
            />
          </li>
        );
      })}
    </ul>
  );
}

function Section({
  kind,
  view,
  context,
  empty,
  onShowMore,
}: {
  kind: SectionKind;
  view: DashboardView;
  context: ListContext;
  empty?: string;
  onShowMore: (section: SectionKind) => void;
}) {
  const i18n = useI18n();
  const headingId = useId();
  const meta = SECTION_META[kind];
  const text = sectionText(i18n, kind);
  const section = view.sections[kind];
  return (
    <section aria-labelledby={headingId} className="sec">
      <h2 id={headingId} className="sec-head">
        <Icon icon={meta.icon} size={16} className={ACCENT_CLASS[meta.accent]} />
        {text.heading}
        <span className="sec-count tnum">{section.total}</span>
      </h2>
      {text.description && <p className="sec-desc">{text.description}</p>}
      {section.sessions.length === 0 ? (
        <p className="sec-line">{empty}</p>
      ) : (
        <SessionList kind={kind} sessions={section.sessions} context={context} />
      )}
      {section.more && (
        <Button size="sm" variant="ghost" className="sec-more" onClick={() => onShowMore(kind)}>
          {i18n.t('common.showMore')}
        </Button>
      )}
    </section>
  );
}

function Others({
  view,
  context,
  onShowMore,
}: {
  view: DashboardView;
  context: ListContext;
  onShowMore: (section: SectionKind) => void;
}) {
  const i18n = useI18n();
  const panelId = useId();
  const [open, setOpen] = useState(false);
  const section = view.sections.other;
  const heading = sectionText(i18n, 'other').heading;
  return (
    <div>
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
      <div id={panelId} hidden={!open}>
        <SessionList kind="other" sessions={section.sessions} context={context} label={heading} />
        {section.more && (
          <Button
            size="sm"
            variant="ghost"
            className="sec-more"
            onClick={() => onShowMore('other')}
          >
            {i18n.t('common.showMore')}
          </Button>
        )}
      </div>
    </div>
  );
}

/** §10.4: nothing waits, unless a session from before the restart still has an unread P1. */
function waitingEmptyLine(i18n: I18n, view: DashboardView): string {
  const lastKnown = new Set(view.sections.lastKnown.sessions.map((session) => sessionKey(session)));
  const stale = view.notifications.some(
    (item) => item.priority === 'p1' && isUnread(item) && lastKnown.has(sessionKey(item)),
  );
  return i18n.t(stale ? 'dash.waitingEmptyStale' : 'dash.waitingEmpty');
}

/** Production Dashboard (D.4 §21, DASHBOARD §6–§10) on the runtime's view. */
export function Dashboard({
  view,
  now,
  segment,
  onSegment,
  selectedKey,
  onOpen,
  onShowMore,
  onClearFilter,
  onIntegrations,
}: DashboardProps) {
  const i18n = useI18n();
  const { t } = i18n;
  const actions = useSessionActions();
  const sessions = useMemo(() => sessionIndex(view), [view]);
  const toneOf = usePaperTone();
  const [renaming, setRenaming] = useState<SessionView | null>(null);
  const context = useMemo<ListContext>(() => {
    const noteTones = new Map<string, PaperTone>();
    for (const [key, item] of bestUnread(view.notifications, sessions)) {
      noteTones.set(key, toneOf(item.receipt));
    }
    return {
      now,
      selectedKey,
      noteTones,
      onOpen,
      onRename: setRenaming,
      actions,
    };
  }, [view, sessions, now, selectedKey, onOpen, actions, toneOf]);

  const segments = useMemo<SegmentItem<Segment>[]>(
    () => [
      {
        value: 'all',
        label: t('section.all.label'),
        shortLabel: t('section.all.label'),
        icon: ALL_ICON,
        accent: 'primary',
        count: sectionTotal(view),
      },
      ...SECTION_ORDER.map((kind) => {
        const meta = SECTION_META[kind];
        const text = sectionText(i18n, kind);
        const count = view.sections[kind].total;
        return {
          value: kind,
          label: text.label,
          shortLabel: text.shortLabel,
          icon: meta.icon,
          accent: meta.accent,
          count,
          highlightCount: kind === 'waiting' && count > 0,
        };
      }),
    ],
    // `i18n` changes with the language, so the labels follow a language switch.
    [view, i18n, t],
  );

  // §10.3: no session from any provider yet.
  if (providerTotals(view.sessionCounts).all === 0) {
    return (
      <>
        <Desk view={view} sessions={sessions} now={now} onOpen={onOpen} />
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

  const filtered = view.provider !== 'all' || segment !== 'all';
  const visible: SectionKind[] =
    segment === 'all'
      ? SECTION_ORDER.filter(
          (kind) => kind !== 'other' && (kind === 'waiting' || view.sections[kind].total > 0),
        )
      : [segment];
  const nothing =
    (segment === 'all' ? sectionTotal(view) : view.sections[segment].total) === 0 && filtered;

  return (
    <>
      <Desk view={view} sessions={sessions} now={now} onOpen={onOpen} />
      <SegmentedNav
        items={segments}
        value={segment}
        onChange={onSegment}
        className="dash-segments"
      />
      {nothing ? (
        <EmptyState
          title={t('dash.filtered.title')}
          action={
            <Button size="sm" onClick={onClearFilter}>
              {t('common.clearFilter')}
            </Button>
          }
        />
      ) : (
        <div className={cn(segment === 'all' && 'dash-all')}>
          {visible.map((kind) => (
            <Section
              key={kind}
              kind={kind}
              view={view}
              context={context}
              onShowMore={onShowMore}
              {...(kind === 'waiting' ? { empty: waitingEmptyLine(i18n, view) } : {})}
            />
          ))}
          {segment === 'all' && view.sections.other.total > 0 && (
            <Others view={view} context={context} onShowMore={onShowMore} />
          )}
        </div>
      )}
      {renaming && <RenameDialog session={renaming} onClose={() => setRenaming(null)} />}
    </>
  );
}
