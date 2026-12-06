//! Pure conversions from runtime types to the UI contract.

use klauvie_core::{NotificationKind, NotificationPriority};
use klauvie_domain::{
    ActivityCategory, AgentState, AttentionKind, Provider, SessionKey, SessionLifecycle,
};
use klauvie_integrations::{
    DataSnapshot, IpcHealth, NotificationSummary, ProviderHealth, RuntimeHealth, RuntimePhase,
    SessionFreshness, SessionSummary, SilentPendingSummary, StorageHealth, UnixMillis,
};

use crate::{
    AppError,
    dto::{
        ActivityCategoryView, ActivityView, AgentStateView, AttentionView, DashboardView,
        FreshnessView, HealthView, IpcHealthView, LifecycleView, Millis, NotificationItem,
        NotificationKindView, PendingSummaryView, PhaseView, PriorityView, ProviderHealthView,
        ProviderView, Receipt, Revision, SessionView, StorageHealthView,
    },
    project_name::project_name,
};

pub fn dashboard_view(
    revision: Revision,
    snapshot: DataSnapshot,
    health: &RuntimeHealth,
    pending: Option<SilentPendingSummary>,
) -> Result<DashboardView, AppError> {
    Ok(DashboardView {
        revision,
        health: health_view(health),
        sessions: snapshot
            .sessions
            .records
            .into_iter()
            .map(session_view)
            .collect::<Result<_, _>>()?,
        more_sessions: snapshot.sessions.next.is_some(),
        notifications: snapshot
            .notifications
            .records
            .into_iter()
            .map(notification_item)
            .collect::<Result<_, _>>()?,
        more_notifications: snapshot.notifications.next.is_some(),
        pending_summary: pending.map(|summary| PendingSummaryView {
            count: u32::try_from(summary.count).unwrap_or(u32::MAX),
        }),
    })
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
    }
}

pub fn provider_view(provider: Provider) -> ProviderView {
    match provider {
        Provider::Claude => ProviderView::Claude,
        Provider::Codex => ProviderView::Codex,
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

fn session_view(session: SessionSummary) -> Result<SessionView, AppError> {
    let SessionKey {
        provider,
        session_id,
    } = session.key;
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
        state: match session.state {
            AgentState::Unknown => AgentStateView::Unknown,
            AgentState::ActivityObserved => AgentStateView::ActivityObserved,
            AgentState::NeedsAttention(kind) => AgentStateView::NeedsAttention {
                attention: attention(kind),
            },
            AgentState::ReadyToReview => AgentStateView::ReadyToReview,
        },
        lifecycle: match session.lifecycle {
            SessionLifecycle::Observed => LifecycleView::Observed,
            SessionLifecycle::Ended => LifecycleView::Ended,
        },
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
        freshness: match session.freshness {
            SessionFreshness::LastKnown => FreshnessView::LastKnown,
            SessionFreshness::LiveVerified => FreshnessView::LiveVerified,
        },
    })
}

fn notification_item(notice: NotificationSummary) -> Result<NotificationItem, AppError> {
    Ok(NotificationItem {
        // Storage assigns positive receipt orders; anything else is corrupt data.
        receipt: Receipt::new(notice.receipt_order).map_err(|_| AppError::Storage)?,
        provider: provider_view(notice.session.provider),
        session_id: notice.session.session_id.as_str().to_owned(),
        kind: match notice.kind {
            NotificationKind::NeedsAttention(kind) => NotificationKindView::NeedsAttention {
                attention: attention(kind),
            },
            NotificationKind::ReadyToReview => NotificationKindView::ReadyToReview,
        },
        priority: match notice.priority {
            NotificationPriority::P1 => PriorityView::P1,
            NotificationPriority::P2 => PriorityView::P2,
        },
        created_at: millis(notice.created_at)?,
        read_at: notice.read_at.map(millis).transpose()?,
        dismissed_at: notice.dismissed_at.map(millis).transpose()?,
    })
}
