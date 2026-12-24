//! Pure conversions from runtime types to the UI contract.

use klauvie_core::{NotificationKind, NotificationPriority};
use klauvie_domain::{
    ActivityCategory, AgentKind, AgentState, AttentionContent, AttentionKind, Provider, SessionId,
    SessionKey, SessionLifecycle,
    content::{ContentText, PermissionOperation},
    project_key,
};
use klauvie_integrations::{
    Editor, IpcHealth, NotificationSummary, OverviewEntry, OverviewGroup, OverviewSnapshot,
    ProviderHealth, RuntimeHealth, RuntimePhase, SessionFreshness, SessionNotificationsSnapshot,
    SessionTally, SilentPendingSummary, StorageHealth, UnixMillis,
};
use klauvie_storage::{DashboardSection, NotificationCount, Sections};

use crate::{
    AppError, InputField,
    dto::{
        ActivityCategoryView, ActivityView, AgentKindView, AgentStateView, AttentionView,
        DashboardView, EditorView, FreshnessView, HealthView, IpcHealthView, LifecycleView, Millis,
        NotificationContentView, NotificationCountView, NotificationItem, NotificationKindView,
        PendingSummaryView, PermissionOperationView, PhaseView, PriorityView, ProviderFilter,
        ProviderHealthView, ProviderView, QuestionOptionView, QuestionView, Receipt, Revision,
        RunningAgentView, SectionKind, SectionView, SectionsView, SessionCountView,
        SessionNotificationsView, SessionRef, SessionView, StorageHealthView,
    },
    project_name::project_name,
};

/// `can_grow` says whether each section's window is still below its maximum.
pub fn dashboard_view(
    revision: Revision,
    overview: OverviewSnapshot,
    health: &RuntimeHealth,
    pending: Option<SilentPendingSummary>,
    can_grow: Sections<bool>,
) -> Result<DashboardView, AppError> {
    let mut sections = overview
        .sections
        .try_map(|section, group| section_view(group, *can_grow.get(section)))?;
    let mut take = |section| std::mem::replace(sections.get_mut(section), empty_section());
    let sections = SectionsView {
        waiting: take(DashboardSection::Waiting),
        review: take(DashboardSection::Review),
        activity: take(DashboardSection::Activity),
        last_known: take(DashboardSection::LastKnown),
        other: take(DashboardSection::Other),
    };
    Ok(DashboardView {
        revision,
        health: health_view(health),
        provider: provider_filter(overview.provider),
        sections,
        session_counts: overview
            .session_counts
            .into_iter()
            .map(session_count)
            .collect(),
        notification_counts: overview
            .notification_counts
            .into_iter()
            .map(notification_count)
            .collect(),
        notifications: overview
            .notifications
            .records
            .into_iter()
            .map(notification_item)
            .collect::<Result<_, _>>()?,
        more_notifications: overview.notifications.next.is_some(),
        pending_summary: pending.map(|summary| PendingSummaryView {
            count: count(summary.count),
        }),
    })
}

/// `can_grow` says whether the active and the dismissed window are below their maximum.
pub fn session_notifications_view(
    revision: Revision,
    key: &SessionKey,
    drawer: SessionNotificationsSnapshot,
    can_grow: (bool, bool),
) -> Result<SessionNotificationsView, AppError> {
    let items = |notices: Vec<NotificationSummary>| {
        notices
            .into_iter()
            .map(notification_item)
            .collect::<Result<Vec<_>, _>>()
    };
    let more = |loaded: usize, total: u64, can_grow: bool| {
        can_grow && u64::try_from(loaded).unwrap_or(u64::MAX) < total
    };
    let active = items(drawer.active)?;
    let dismissed = items(drawer.dismissed)?;
    Ok(SessionNotificationsView {
        revision,
        provider: provider_view(key.provider),
        session_id: key.session_id.as_str().to_owned(),
        session: drawer
            .session
            .map(|session| {
                session_view(OverviewEntry {
                    session,
                    unread_notifications: count(drawer.unread_total),
                    active_notifications: count(drawer.active_total),
                })
            })
            .transpose()?,
        more_active: more(active.len(), drawer.active_total, can_grow.0),
        active,
        active_total: count(drawer.active_total),
        more_dismissed: more(dismissed.len(), drawer.dismissed_total, can_grow.1),
        dismissed,
        dismissed_total: count(drawer.dismissed_total),
    })
}

pub fn section(kind: SectionKind) -> DashboardSection {
    match kind {
        SectionKind::Waiting => DashboardSection::Waiting,
        SectionKind::Review => DashboardSection::Review,
        SectionKind::Activity => DashboardSection::Activity,
        SectionKind::LastKnown => DashboardSection::LastKnown,
        SectionKind::Other => DashboardSection::Other,
    }
}

pub fn provider(filter: ProviderFilter) -> Option<Provider> {
    match filter {
        ProviderFilter::All => None,
        ProviderFilter::Claude => Some(Provider::Claude),
        ProviderFilter::Codex => Some(Provider::Codex),
    }
}

fn provider_filter(provider: Option<Provider>) -> ProviderFilter {
    match provider {
        None => ProviderFilter::All,
        Some(Provider::Claude) => ProviderFilter::Claude,
        Some(Provider::Codex) => ProviderFilter::Codex,
    }
}

/// The UI's session reference must pass the same validation as hook input.
pub fn session_key(session: &SessionRef) -> Result<SessionKey, AppError> {
    let session_id = SessionId::new(&session.session_id).map_err(|_| AppError::InvalidInput {
        field: InputField::Session,
    })?;
    Ok(SessionKey {
        provider: match session.provider {
            ProviderView::Claude => Provider::Claude,
            ProviderView::Codex => Provider::Codex,
        },
        session_id,
    })
}

fn empty_section() -> SectionView {
    SectionView {
        sessions: Vec::new(),
        total: 0,
        more: false,
    }
}

fn section_view(group: OverviewGroup, can_grow: bool) -> Result<SectionView, AppError> {
    let sessions = sessions(group.entries)?;
    Ok(SectionView {
        more: can_grow && u64::try_from(sessions.len()).unwrap_or(u64::MAX) < group.total,
        total: count(group.total),
        sessions,
    })
}

/// Counts beyond `u32::MAX` are not reachable in a local database; saturate rather than fail.
pub(crate) fn count(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn sessions(entries: Vec<OverviewEntry>) -> Result<Vec<SessionView>, AppError> {
    entries.into_iter().map(session_view).collect()
}

pub fn health_view(health: &RuntimeHealth) -> HealthView {
    HealthView {
        phase: match health.phase {
            RuntimePhase::Starting => PhaseView::Starting,
            RuntimePhase::MonitoringReady => PhaseView::MonitoringReady,
            RuntimePhase::Degraded => PhaseView::Degraded,
            RuntimePhase::ShuttingDown => PhaseView::ShuttingDown,
            RuntimePhase::Stopped => PhaseView::Stopped,
        },
        storage: match health.sqlite {
            StorageHealth::Healthy => StorageHealthView::Healthy,
            StorageHealth::Busy(_) => StorageHealthView::Busy,
            StorageHealth::ManualRetryRequired(_) => StorageHealthView::ManualRetryRequired,
        },
        ipc: match health.ipc {
            IpcHealth::Ready => IpcHealthView::Ready,
            IpcHealth::Disconnected => IpcHealthView::Disconnected,
            IpcHealth::Retrying { attempt, delay, .. } => IpcHealthView::Retrying {
                attempt,
                delay_ms: u32::try_from(delay.as_millis()).unwrap_or(u32::MAX),
            },
            IpcHealth::Unavailable { .. } => IpcHealthView::Unavailable,
        },
        claude: provider_health(health.claude),
        codex: provider_health(health.codex),
        maintenance_failed: health.maintenance_error.is_some(),
        quarantined_recovery_copies: u32::try_from(health.quarantined_recovery_copies)
            .unwrap_or(u32::MAX),
        startup_failed: health.startup_error.is_some(),
        trust_load_failed: health.panel_trust_error.is_some(),
    }
}

pub fn provider_view(provider: Provider) -> ProviderView {
    match provider {
        Provider::Claude => ProviderView::Claude,
        Provider::Codex => ProviderView::Codex,
    }
}

pub fn editor(editor: EditorView) -> Editor {
    match editor {
        EditorView::Stable => Editor::Stable,
        EditorView::Insiders => Editor::Insiders,
    }
}

pub fn editor_view(editor: Editor) -> EditorView {
    match editor {
        Editor::Stable => EditorView::Stable,
        Editor::Insiders => EditorView::Insiders,
    }
}

fn provider_health(health: ProviderHealth) -> ProviderHealthView {
    match health {
        ProviderHealth::Unknown => ProviderHealthView::Unknown,
        ProviderHealth::Configured => ProviderHealthView::Configured,
        ProviderHealth::AuthenticatedLocalTransport => {
            ProviderHealthView::AuthenticatedLocalTransport
        }
        ProviderHealth::VerifiedPanelDelivery => ProviderHealthView::VerifiedPanelDelivery,
    }
}

fn attention(kind: AttentionKind) -> AttentionView {
    match kind {
        AttentionKind::Question => AttentionView::Question,
        AttentionKind::Permission => AttentionView::Permission,
        AttentionKind::Other => AttentionView::Other,
    }
}

fn millis(time: UnixMillis) -> Result<Millis, AppError> {
    Millis::new(time.0)
}

fn session_view(entry: OverviewEntry) -> Result<SessionView, AppError> {
    let session = entry.session;
    let SessionKey {
        provider,
        session_id,
    } = session.key;
    let project = session.metadata.workspace.as_ref().map(project_key);
    let workspace = session.metadata.workspace.map(|id| id.as_str().to_owned());
    Ok(SessionView {
        provider: provider_view(provider),
        session_id: session_id.as_str().to_owned(),
        project_name: workspace.as_deref().and_then(project_name),
        workspace,
        configuration_id: session
            .metadata
            .configuration
            .map(|id| id.as_str().to_owned()),
        state: agent_state(session.state),
        lifecycle: lifecycle(session.lifecycle),
        last_seen_at: millis(session.last_seen_at)?,
        state_changed_at: session.state_changed_at.map(millis).transpose()?,
        last_activity: session
            .last_activity
            .map(|(activity, at)| {
                Ok::<_, AppError>(ActivityView {
                    category: match activity.category {
                        ActivityCategory::FileRead => ActivityCategoryView::FileRead,
                        ActivityCategory::FileEdit => ActivityCategoryView::FileEdit,
                        ActivityCategory::CommandExecution => {
                            ActivityCategoryView::CommandExecution
                        }
                        ActivityCategory::Search => ActivityCategoryView::Search,
                        ActivityCategory::ToolActivity => ActivityCategoryView::ToolActivity,
                        ActivityCategory::Other => ActivityCategoryView::Other,
                    },
                    tool_name: activity.tool_name,
                    at: millis(at)?,
                })
            })
            .transpose()?,
        freshness: freshness(session.freshness),
        unread_notifications: entry.unread_notifications,
        active_notifications: entry.active_notifications,
        agents: session
            .agents
            .into_iter()
            .map(|agent| RunningAgentView {
                kind: match agent.kind {
                    AgentKind::Subagent => AgentKindView::Subagent,
                    AgentKind::Workflow => AgentKindView::Workflow,
                    AgentKind::Teammate => AgentKindView::Teammate,
                    AgentKind::CloudSession => AgentKindView::CloudSession,
                },
                name: agent.name.map(|name| name.to_string()),
            })
            .collect(),
        number: session.label.ordinal,
        name: session.label.name.map(|name| name.to_string()),
        title: session.label.title.map(|title| title.to_string()),
        project_key: project,
    })
}

fn agent_state(state: AgentState) -> AgentStateView {
    match state {
        AgentState::Unknown => AgentStateView::Unknown,
        AgentState::ActivityObserved => AgentStateView::ActivityObserved,
        AgentState::NeedsAttention(kind) => AgentStateView::NeedsAttention {
            attention: attention(kind),
        },
        AgentState::ReadyToReview => AgentStateView::ReadyToReview,
        AgentState::Stopped => AgentStateView::Stopped,
    }
}

fn lifecycle(lifecycle: SessionLifecycle) -> LifecycleView {
    match lifecycle {
        SessionLifecycle::Observed => LifecycleView::Observed,
        SessionLifecycle::Ended => LifecycleView::Ended,
    }
}

fn freshness(freshness: SessionFreshness) -> FreshnessView {
    match freshness {
        SessionFreshness::LastKnown => FreshnessView::LastKnown,
        SessionFreshness::LiveVerified => FreshnessView::LiveVerified,
    }
}

fn notification_kind(kind: NotificationKind) -> NotificationKindView {
    match kind {
        NotificationKind::NeedsAttention(kind) => NotificationKindView::NeedsAttention {
            attention: attention(kind),
        },
        NotificationKind::ReadyToReview => NotificationKindView::ReadyToReview,
    }
}

fn priority(priority: NotificationPriority) -> PriorityView {
    match priority {
        NotificationPriority::P1 => PriorityView::P1,
        NotificationPriority::P2 => PriorityView::P2,
    }
}

fn session_count(tally: SessionTally) -> SessionCountView {
    SessionCountView {
        provider: provider_view(tally.provider),
        state: agent_state(tally.state),
        lifecycle: lifecycle(tally.lifecycle),
        freshness: freshness(tally.freshness),
        count: count(tally.count),
    }
}

fn notification_count(tally: NotificationCount) -> NotificationCountView {
    NotificationCountView {
        provider: provider_view(tally.provider),
        kind: notification_kind(tally.kind),
        priority: priority(tally.priority),
        read: tally.read,
        dismissed: tally.dismissed,
        count: count(tally.count),
    }
}

pub(crate) fn notification_item(notice: NotificationSummary) -> Result<NotificationItem, AppError> {
    Ok(NotificationItem {
        // Storage assigns positive receipt orders; anything else is corrupt data.
        receipt: Receipt::new(notice.receipt_order).map_err(|_| AppError::Storage)?,
        provider: provider_view(notice.session.provider),
        session_id: notice.session.session_id.as_str().to_owned(),
        kind: notification_kind(notice.kind),
        priority: priority(notice.priority),
        created_at: millis(notice.created_at)?,
        read_at: notice.read_at.map(millis).transpose()?,
        dismissed_at: notice.dismissed_at.map(millis).transpose()?,
        content: notice.content.as_ref().map(content_view),
    })
}

fn content_view(content: &AttentionContent) -> NotificationContentView {
    let text = |text: &ContentText| text.as_str().to_owned();
    match content {
        AttentionContent::Questions(set) => NotificationContentView::Questions {
            questions: set
                .questions()
                .iter()
                .map(|question| QuestionView {
                    header: question.header().map(text),
                    text: text(question.text()),
                    options: question
                        .options()
                        .iter()
                        .map(|option| QuestionOptionView {
                            label: text(&option.label),
                            description: option.description.as_ref().map(text),
                        })
                        .collect(),
                    multi_select: question.multi_select(),
                })
                .collect(),
            truncated: set.truncated(),
        },
        AttentionContent::Permission(summary) => NotificationContentView::Permission {
            tool: text(&summary.tool),
            operation: match summary.operation {
                PermissionOperation::Command => PermissionOperationView::Command,
                PermissionOperation::FileEdit => PermissionOperationView::FileEdit,
                PermissionOperation::FileRead => PermissionOperationView::FileRead,
                PermissionOperation::Search => PermissionOperationView::Search,
                PermissionOperation::Other => PermissionOperationView::Other,
            },
            target: summary.target.as_ref().map(text),
            program: summary.program.as_ref().map(text),
            detail: summary.detail.as_ref().map(text),
            truncated: summary.truncated,
        },
    }
}
