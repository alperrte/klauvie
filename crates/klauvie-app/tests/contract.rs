//! The JSON shape the desktop front end relies on. The sample file is shared with the
//! TypeScript contract test. Regenerate it with `KLAUVIE_UPDATE_CONTRACT=1` after an
//! intentional DTO change, then review the diff.

use std::path::PathBuf;

use klauvie_app::{
    AppError, InputField,
    dto::{
        ActivityCategoryView, ActivityView, AgentStateView, AttentionView, DashboardView,
        FreshnessView, HealthView, IpcHealthView, LifecycleView, Millis, MutationOutcome,
        NotificationItem, NotificationKindView, PendingSummaryView, PhaseView, PriorityView,
        ProviderHealthView, ProviderView, Receipt, Revision, SessionView, StorageHealthView,
    },
};

/// 2^53 + 1: the smallest integer a JavaScript number cannot hold exactly.
const UNSAFE_IN_JS: u64 = (1 << 53) + 1;

fn sample() -> DashboardView {
    DashboardView {
        revision: Revision(UNSAFE_IN_JS),
        health: HealthView {
            phase: PhaseView::MonitoringReady,
            storage: StorageHealthView::Healthy,
            ipc: IpcHealthView::Retrying {
                attempt: 2,
                delay_ms: 500,
            },
            claude: ProviderHealthView::VerifiedPanelDelivery,
            codex: ProviderHealthView::Unknown,
            maintenance_failed: false,
            quarantined_recovery_copies: 0,
            startup_failed: false,
        },
        sessions: vec![
            SessionView {
                provider: ProviderView::Claude,
                session_id: "session-question".into(),
                project_name: Some("demo-repo".into()),
                workspace: Some(r"C:\work\demo-repo".into()),
                configuration_id: Some("a".repeat(64)),
                state: AgentStateView::NeedsAttention {
                    attention: AttentionView::Question,
                },
                lifecycle: LifecycleView::Observed,
                last_seen_at: Millis::new(1_765_000_000_000).unwrap(),
                state_changed_at: Some(Millis::new(1_765_000_000_000).unwrap()),
                last_activity: Some(ActivityView {
                    category: ActivityCategoryView::FileEdit,
                    tool_name: Some("Write"),
                    at: Millis::new(1_764_999_990_000).unwrap(),
                }),
                freshness: FreshnessView::LiveVerified,
            },
            SessionView {
                provider: ProviderView::Codex,
                session_id: "session-ready".into(),
                project_name: None,
                workspace: None,
                configuration_id: None,
                state: AgentStateView::ReadyToReview,
                lifecycle: LifecycleView::Ended,
                last_seen_at: Millis::new(1_764_990_000_000).unwrap(),
                state_changed_at: None,
                last_activity: None,
                freshness: FreshnessView::LastKnown,
            },
        ],
        more_sessions: false,
        notifications: vec![
            NotificationItem {
                receipt: Receipt::new(i64::MAX).unwrap(),
                provider: ProviderView::Claude,
                session_id: "session-question".into(),
                kind: NotificationKindView::NeedsAttention {
                    attention: AttentionView::Question,
                },
                priority: PriorityView::P1,
                created_at: Millis::new(1_765_000_000_000).unwrap(),
                read_at: None,
                dismissed_at: None,
            },
            NotificationItem {
                receipt: Receipt::new(UNSAFE_IN_JS as i64).unwrap(),
                provider: ProviderView::Codex,
                session_id: "session-ready".into(),
                kind: NotificationKindView::ReadyToReview,
                priority: PriorityView::P2,
                created_at: Millis::new(1_764_990_000_000).unwrap(),
                read_at: Some(Millis::new(1_764_990_100_000).unwrap()),
                dismissed_at: None,
            },
        ],
        more_notifications: true,
        pending_summary: Some(PendingSummaryView { count: 3 }),
    }
}

fn sample_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/contract/dashboard.sample.json")
}

#[test]
fn dashboard_json_matches_the_shared_sample() {
    let mut json = serde_json::to_string_pretty(&sample()).unwrap();
    json.push('\n');
    let path = sample_path();
    if std::env::var_os("KLAUVIE_UPDATE_CONTRACT").is_some_and(|value| value == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &json).unwrap();
    }
    let stored = std::fs::read_to_string(&path)
        .expect("missing sample; run with KLAUVIE_UPDATE_CONTRACT=1")
        .replace("\r\n", "\n");
    assert_eq!(
        stored, json,
        "DTO shape changed; regenerate and review the sample"
    );
}

#[test]
fn sixty_four_bit_values_travel_as_decimal_strings() {
    let json = serde_json::to_value(sample()).unwrap();
    assert_eq!(json["revision"], "9007199254740993");
    assert_eq!(json["notifications"][0]["receipt"], "9223372036854775807");
    assert_eq!(json["notifications"][1]["receipt"], "9007199254740993");
    assert_eq!(
        serde_json::to_value(Revision(u64::MAX)).unwrap(),
        "18446744073709551615"
    );
    // Fields inside tagged variants are camelCase too.
    assert_eq!(json["health"]["ipc"]["delayMs"], 500);
    assert!(json["health"]["ipc"].get("delay_ms").is_none());
    // Timestamps stay numbers because they are below 2^53.
    assert!(json["sessions"][0]["lastSeenAt"].is_i64());

    for value in [i64::MAX, UNSAFE_IN_JS as i64, 1] {
        let receipt = Receipt::new(value).unwrap();
        let text = serde_json::to_string(&receipt).unwrap();
        let back: Receipt = serde_json::from_str(&text).unwrap();
        assert_eq!(back, receipt);
    }
    // A receipt sent as a JSON number is refused; the front end must keep it a string.
    assert!(serde_json::from_str::<Receipt>("42").is_err());
    assert!(serde_json::from_str::<Receipt>("\"0\"").is_err());
}

#[test]
fn errors_are_tagged_and_carry_no_detail() {
    assert_eq!(
        serde_json::to_value(AppError::Busy).unwrap(),
        serde_json::json!({ "kind": "busy" })
    );
    assert_eq!(
        serde_json::to_value(AppError::InvalidInput {
            field: InputField::Receipt
        })
        .unwrap(),
        serde_json::json!({ "kind": "invalidInput", "field": "receipt" })
    );
    assert_eq!(
        serde_json::to_value(MutationOutcome { changed: true }).unwrap(),
        serde_json::json!({ "changed": true })
    );
}

fn wire<T: serde::Serialize>(value: T) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

/// Every value the front end switches on, so a rename anywhere breaks this test.
#[test]
fn every_enum_value_keeps_its_wire_name() {
    use serde_json::json;
    let attention = |attention| AgentStateView::NeedsAttention { attention };
    for (value, expected) in [
        (wire(ProviderView::Claude), json!("claude")),
        (wire(ProviderView::Codex), json!("codex")),
        (wire(AttentionView::Question), json!("question")),
        (wire(AttentionView::Permission), json!("permission")),
        (wire(AttentionView::Other), json!("other")),
        (wire(AgentStateView::Unknown), json!({ "kind": "unknown" })),
        (
            wire(AgentStateView::ActivityObserved),
            json!({ "kind": "activityObserved" }),
        ),
        (
            wire(attention(AttentionView::Permission)),
            json!({ "kind": "needsAttention", "attention": "permission" }),
        ),
        (
            wire(AgentStateView::ReadyToReview),
            json!({ "kind": "readyToReview" }),
        ),
        (wire(LifecycleView::Observed), json!("observed")),
        (wire(LifecycleView::Ended), json!("ended")),
        (wire(FreshnessView::LastKnown), json!("lastKnown")),
        (wire(FreshnessView::LiveVerified), json!("liveVerified")),
        (wire(ActivityCategoryView::FileRead), json!("fileRead")),
        (wire(ActivityCategoryView::FileEdit), json!("fileEdit")),
        (
            wire(ActivityCategoryView::CommandExecution),
            json!("commandExecution"),
        ),
        (wire(ActivityCategoryView::Search), json!("search")),
        (
            wire(ActivityCategoryView::ToolActivity),
            json!("toolActivity"),
        ),
        (wire(ActivityCategoryView::Other), json!("other")),
        (
            wire(NotificationKindView::NeedsAttention {
                attention: AttentionView::Other,
            }),
            json!({ "kind": "needsAttention", "attention": "other" }),
        ),
        (
            wire(NotificationKindView::ReadyToReview),
            json!({ "kind": "readyToReview" }),
        ),
        (wire(PriorityView::P1), json!("p1")),
        (wire(PriorityView::P2), json!("p2")),
        (wire(PhaseView::Starting), json!("starting")),
        (wire(PhaseView::MonitoringReady), json!("monitoringReady")),
        (wire(PhaseView::Degraded), json!("degraded")),
        (wire(PhaseView::ShuttingDown), json!("shuttingDown")),
        (wire(PhaseView::Stopped), json!("stopped")),
        (wire(StorageHealthView::Healthy), json!("healthy")),
        (wire(StorageHealthView::Busy), json!("busy")),
        (
            wire(StorageHealthView::ManualRetryRequired),
            json!("manualRetryRequired"),
        ),
        (wire(IpcHealthView::Ready), json!({ "kind": "ready" })),
        (
            wire(IpcHealthView::Disconnected),
            json!({ "kind": "disconnected" }),
        ),
        (
            wire(IpcHealthView::Retrying {
                attempt: 1,
                delay_ms: 250,
            }),
            json!({ "kind": "retrying", "attempt": 1, "delayMs": 250 }),
        ),
        (
            wire(IpcHealthView::Unavailable),
            json!({ "kind": "unavailable" }),
        ),
        (wire(ProviderHealthView::Unknown), json!("unknown")),
        (wire(ProviderHealthView::Configured), json!("configured")),
        (
            wire(ProviderHealthView::AuthenticatedLocalTransport),
            json!("authenticatedLocalTransport"),
        ),
        (
            wire(ProviderHealthView::VerifiedPanelDelivery),
            json!("verifiedPanelDelivery"),
        ),
        (wire(AppError::Busy), json!({ "kind": "busy" })),
        (wire(AppError::Timeout), json!({ "kind": "timeout" })),
        (
            wire(AppError::ShuttingDown),
            json!({ "kind": "shuttingDown" }),
        ),
        (
            wire(AppError::AlreadyRunning),
            json!({ "kind": "alreadyRunning" }),
        ),
        (
            wire(AppError::RuntimeUnavailable),
            json!({ "kind": "runtimeUnavailable" }),
        ),
        (wire(AppError::NotFound), json!({ "kind": "notFound" })),
        (wire(AppError::Storage), json!({ "kind": "storage" })),
        (wire(AppError::Internal), json!({ "kind": "internal" })),
    ] {
        assert_eq!(value, expected);
    }
}
