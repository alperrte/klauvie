//! The JSON shape the desktop front end relies on. The sample files are shared with the
//! TypeScript contract test. Regenerate them with `KLAUVIE_UPDATE_CONTRACT=1` after an
//! intentional DTO change, then review the diff.

use std::path::PathBuf;

use klauvie_app::{
    AppError, BridgeProblem, FolderProblem, InputField, SessionProblem, SetupProblem, TrustProblem,
    dto::{
        AccountLimitsView, AccountUsageView, ActivityCategoryView, ActivityView, AgentKindView,
        AgentStateView, AttentionView, BridgeTargetView, BridgeView, CapabilityOptionView,
        CapabilityView, CenterCounts, CenterFilterInput, CenterItem, CenterKind, CenterProject,
        CenterQuery, CenterStatus, CenterView, ChangeAction, ChangeOutcome, ChangeTarget,
        ConfigurationRef, ConnectionHealthView, ConnectionStatusView, DashboardView, EditorView,
        EnvironmentView, ForgetTarget, FoundConfigurationView, FreshnessView, HealthView, HookView,
        IpcHealthView, LifecycleView, LimitKind, LimitNoticeView, LimitSourceView, Millis,
        MutationOutcome, NotificationChange, NotificationContentView, NotificationCountView,
        NotificationItem, NotificationKindView, NotificationList, OnboardingChange,
        OnboardingStatusView, OnboardingStepView, OnboardingView, PendingSummaryView,
        PermissionOperationView, PhaseView, PopupId, PopupKind, PopupView, PresenceView,
        PriorityView, ProviderFilter, ProviderHealthView, ProviderUsageView, ProviderView,
        QuestionOptionView, QuestionView, Receipt, Retention, Revision, RunningAgentView,
        ScopeView, SectionKind, SectionView, SectionsView, SessionCountView,
        SessionNotificationsView, SessionRef, SessionView, SetupKind, SetupPlanView,
        StorageHealthView, SurfaceView, TrustApproval, TrustCandidateView, TrustRecordView,
        TrustValidityView, TrustView, UsageGap, UsageView, UsageWindowView,
    },
};

/// 2^53 + 1: the smallest integer a JavaScript number cannot hold exactly.
const UNSAFE_IN_JS: u64 = (1 << 53) + 1;

fn question_session() -> SessionView {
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
        unread_notifications: 1,
        active_notifications: 1,
        agents: vec![RunningAgentView {
            kind: AgentKindView::Subagent,
            name: Some("Explore".into()),
        }],
        awaits_tasks: false,
        number: Some(2),
        name: Some("Ödeme akışı".into()),
        title: None,
        project_key: Some(r"c:\work\demo-repo".into()),
    }
}

fn question_notification() -> NotificationItem {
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
        content: Some(NotificationContentView::Questions {
            questions: vec![QuestionView {
                header: Some("Storage".into()),
                text: "Which storage should the cache use?".into(),
                options: vec![
                    QuestionOptionView {
                        label: "SQLite".into(),
                        description: Some("One local file".into()),
                    },
                    QuestionOptionView {
                        label: "Memory".into(),
                        description: None,
                    },
                ],
                multi_select: Some(false),
            }],
            truncated: false,
        }),
    }
}

fn empty_section() -> SectionView {
    SectionView {
        sessions: Vec::new(),
        total: 0,
        more: false,
    }
}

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
            trust_load_failed: false,
        },
        provider: ProviderFilter::All,
        sections: SectionsView {
            waiting: SectionView {
                sessions: vec![question_session()],
                total: 201,
                more: true,
            },
            review: empty_section(),
            activity: SectionView {
                sessions: vec![SessionView {
                    provider: ProviderView::Claude,
                    session_id: "session-activity".into(),
                    project_name: Some("demo-repo".into()),
                    workspace: Some(r"C:\work\demo-repo".into()),
                    configuration_id: None,
                    state: AgentStateView::ActivityObserved,
                    lifecycle: LifecycleView::Observed,
                    last_seen_at: Millis::new(1_764_980_000_000).unwrap(),
                    state_changed_at: Some(Millis::new(1_764_970_000_000).unwrap()),
                    last_activity: None,
                    freshness: FreshnessView::LiveVerified,
                    unread_notifications: 0,
                    active_notifications: 0,
                    agents: Vec::new(),
                    awaits_tasks: true,
                    number: Some(1),
                    name: None,
                    title: Some("Fix the login".into()),
                    project_key: Some(r"c:\work\demo-repo".into()),
                }],
                total: 1,
                more: false,
            },
            last_known: empty_section(),
            other: SectionView {
                sessions: vec![SessionView {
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
                    unread_notifications: 0,
                    active_notifications: 1,
                    agents: Vec::new(),
                    awaits_tasks: false,
                    number: Some(1),
                    name: None,
                    title: None,
                    project_key: None,
                }],
                total: 260,
                more: true,
            },
        },
        session_counts: vec![
            SessionCountView {
                provider: ProviderView::Claude,
                state: AgentStateView::NeedsAttention {
                    attention: AttentionView::Question,
                },
                lifecycle: LifecycleView::Observed,
                freshness: FreshnessView::LiveVerified,
                count: 1,
            },
            SessionCountView {
                provider: ProviderView::Codex,
                state: AgentStateView::ReadyToReview,
                lifecycle: LifecycleView::Ended,
                freshness: FreshnessView::LastKnown,
                count: 200,
            },
        ],
        notification_counts: vec![
            NotificationCountView {
                provider: ProviderView::Claude,
                kind: NotificationKindView::NeedsAttention {
                    attention: AttentionView::Question,
                },
                priority: PriorityView::P1,
                read: false,
                dismissed: false,
                count: 1,
            },
            NotificationCountView {
                provider: ProviderView::Codex,
                kind: NotificationKindView::ReadyToReview,
                priority: PriorityView::P2,
                read: true,
                dismissed: true,
                count: 4,
            },
        ],
        notifications: vec![
            question_notification(),
            NotificationItem {
                receipt: Receipt::new(UNSAFE_IN_JS as i64).unwrap(),
                provider: ProviderView::Codex,
                session_id: "session-ready".into(),
                kind: NotificationKindView::ReadyToReview,
                priority: PriorityView::P2,
                created_at: Millis::new(1_764_990_000_000).unwrap(),
                read_at: Some(Millis::new(1_764_990_100_000).unwrap()),
                dismissed_at: None,
                content: None,
            },
        ],
        more_notifications: true,
        pending_summary: Some(PendingSummaryView { count: 3 }),
    }
}

fn drawer_sample() -> SessionNotificationsView {
    SessionNotificationsView {
        revision: Revision(UNSAFE_IN_JS),
        provider: ProviderView::Claude,
        session_id: "session-question".into(),
        session: Some(question_session()),
        active: vec![question_notification()],
        active_total: 1,
        more_active: false,
        dismissed: vec![NotificationItem {
            receipt: Receipt::new(7).unwrap(),
            provider: ProviderView::Claude,
            session_id: "session-question".into(),
            kind: NotificationKindView::NeedsAttention {
                attention: AttentionView::Permission,
            },
            priority: PriorityView::P1,
            created_at: Millis::new(1_764_990_000_000).unwrap(),
            read_at: Some(Millis::new(1_764_990_100_000).unwrap()),
            dismissed_at: Some(Millis::new(1_764_990_200_000).unwrap()),
            content: Some(NotificationContentView::Permission {
                tool: "Edit".into(),
                operation: PermissionOperationView::FileEdit,
                target: Some("main.rs".into()),
                program: None,
                detail: None,
                truncated: false,
            }),
        }],
        dismissed_total: 51,
        more_dismissed: true,
    }
}

const CONFIGURATION_ID: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";

fn trust_sample() -> TrustView {
    let option = |capability, vs_code_panel| CapabilityOptionView {
        capability,
        vs_code_panel,
        cli: false,
    };
    TrustView {
        contract_version: 2,
        claude_limits: AccountLimitsView::On,
        records: vec![TrustRecordView {
            provider: ProviderView::Claude,
            configuration_id: CONFIGURATION_ID.into(),
            scope: Some(ScopeView::User),
            surface: Some(SurfaceView::VsCodePanel),
            directory: "C:\\Users\\dev\\.claude".into(),
            approved_at: Millis::new(1_767_312_000_000).unwrap(),
            contract_version: 1,
            validity: TrustValidityView::Valid,
            status: ConnectionStatusView::Problem,
            selected: vec![CapabilityView::Stop, CapabilityView::ClaudeWrite],
            active: vec![CapabilityView::Stop],
            withdrawn: vec![CapabilityView::ClaudeWrite],
        }],
        candidates: vec![TrustCandidateView {
            provider: ProviderView::Codex,
            configuration_id: CONFIGURATION_ID.replace('0', "a"),
            scope: ScopeView::Project,
            directory: "C:\\work\\repo\\.codex".into(),
            status: ConnectionStatusView::Undetermined,
            live_verified: false,
            health: ConnectionHealthView::NotChecked,
            provider_review_may_be_required: true,
            receiver_authenticated: false,
            time_limit_outdated: false,
            capabilities: vec![option(CapabilityView::Stop, true)],
            trusted: false,
            status_line: Some(LimitSourceView::NotInstalled),
            limits_plugin: Some(LimitSourceView::Installed),
        }],
        unreadable: vec![ProviderView::Codex],
        load_failed: false,
    }
}

#[test]
fn trust_json_matches_the_shared_sample() {
    matches_sample("trust", &trust_sample());
}

#[test]
fn trust_inputs_name_a_configuration_never_a_path() {
    use serde_json::from_str;
    let reference: ConfigurationRef = from_str(&format!(
        r#"{{ "provider": "claude", "configurationId": "{CONFIGURATION_ID}" }}"#
    ))
    .unwrap();
    assert_eq!(reference.configuration_id, CONFIGURATION_ID);
    assert!(
        from_str::<ConfigurationRef>(&format!(
            r#"{{ "provider": "claude", "configurationId": "{CONFIGURATION_ID}", "directory": "C:\\" }}"#
        ))
        .is_err()
    );
    let approval: TrustApproval = from_str(&format!(
        r#"{{ "provider": "claude", "configurationId": "{CONFIGURATION_ID}",
             "surface": "vsCodePanel", "capabilities": ["stop", "claudeAskUserQuestion"] }}"#
    ))
    .unwrap();
    assert_eq!(approval.surface, SurfaceView::VsCodePanel);
    assert_eq!(
        approval.capabilities,
        vec![CapabilityView::Stop, CapabilityView::ClaudeAskUserQuestion]
    );
    assert!(
        from_str::<TrustApproval>(&format!(
            r#"{{ "provider": "claude", "configurationId": "{CONFIGURATION_ID}",
                 "surface": "vsCodePanel", "capabilities": [], "userApproved": true }}"#
        ))
        .is_err()
    );
}

#[test]
fn setup_plans_use_the_shape_the_ui_expects() {
    let plan = SetupPlanView {
        plan_id: 7,
        kind: SetupKind::RepairHooks,
        provider: ProviderView::Claude,
        file: r"C:\Users\dev\.claude\settings.json".into(),
        added: vec!["SessionEnd".into()],
        updated: Vec::new(),
        removed: Vec::new(),
        keeps_backup: true,
        provider_review_required: false,
        keeps_own_status_line: true,
    };
    assert_eq!(
        serde_json::to_value(plan).unwrap(),
        serde_json::json!({
            "planId": 7,
            "kind": "repairHooks",
            "provider": "claude",
            "file": r"C:\Users\dev\.claude\settings.json",
            "added": ["SessionEnd"],
            "updated": [],
            "removed": [],
            "keepsBackup": true,
            "providerReviewRequired": false,
            "keepsOwnStatusLine": true
        })
    );
}

#[test]
fn folder_and_trust_errors_carry_only_a_reason() {
    assert_eq!(
        serde_json::to_value(AppError::Folder {
            reason: FolderProblem::NetworkLocation
        })
        .unwrap(),
        serde_json::json!({ "kind": "folder", "reason": "networkLocation" })
    );
    assert_eq!(
        serde_json::to_value(AppError::Session {
            reason: SessionProblem::NoBridge
        })
        .unwrap(),
        serde_json::json!({ "kind": "session", "reason": "noBridge" })
    );
    assert_eq!(
        serde_json::to_value(AppError::Trust {
            reason: TrustProblem::HealthNotVerified
        })
        .unwrap(),
        serde_json::json!({ "kind": "trust", "reason": "healthNotVerified" })
    );
    assert_eq!(
        serde_json::to_value(AppError::Setup {
            reason: SetupProblem::NothingToChange
        })
        .unwrap(),
        serde_json::json!({ "kind": "setup", "reason": "nothingToChange" })
    );
    assert_eq!(
        serde_json::to_value(AppError::Bridge {
            reason: BridgeProblem::PackageMissing
        })
        .unwrap(),
        serde_json::json!({ "kind": "bridge", "reason": "packageMissing" })
    );
    assert_eq!(
        serde_json::from_str::<Vec<EditorView>>(r#"["stable","insiders"]"#).unwrap(),
        [EditorView::Stable, EditorView::Insiders]
    );
    assert_eq!(
        serde_json::to_value(AppError::RateLimited).unwrap(),
        serde_json::json!({ "kind": "rateLimited" })
    );
}

fn center_sample() -> CenterView {
    CenterView {
        revision: Revision(UNSAFE_IN_JS),
        items: vec![CenterItem {
            notification: question_notification(),
            project_name: Some("demo-repo".into()),
        }],
        total: 120,
        more: true,
        can_grow: true,
        through: Some(Receipt::new(i64::MAX).unwrap()),
        counts: CenterCounts {
            unread: 5,
            read: 100,
            dismissed: 15,
        },
        totals: CenterCounts {
            unread: 9,
            read: 120,
            dismissed: 30,
        },
        projects: vec![CenterProject {
            name: "demo-repo".into(),
            count: 159,
        }],
    }
}

#[test]
fn center_json_matches_the_shared_sample() {
    matches_sample("center", &center_sample());
}

#[test]
fn center_inputs_use_wire_names_and_refuse_unknown_fields() {
    use serde_json::from_str;
    let query: CenterQuery = from_str(
        r#"{ "filter": { "status": "unread", "provider": "codex", "project": "demo",
             "kind": "otherAttention", "since": 1, "until": 2, "search": "x" }, "limit": 50 }"#,
    )
    .unwrap();
    assert_eq!(query.filter.status, CenterStatus::Unread);
    assert_eq!(query.filter.kind, Some(CenterKind::OtherAttention));
    assert_eq!(query.limit, 50);
    // Missing filter fields mean "no filter".
    let all: CenterQuery = from_str(r#"{ "filter": {}, "limit": 1 }"#).unwrap();
    assert_eq!(all.filter, CenterFilterInput::default());
    assert!(from_str::<CenterQuery>(r#"{ "filter": {}, "limit": 1, "path": "C:\\" }"#).is_err());
    assert!(
        from_str::<CenterQuery>(r#"{ "filter": { "workspace": "C:\\" }, "limit": 1 }"#).is_err()
    );

    let selected: NotificationChange = from_str(
        r#"{ "action": "delete", "target": { "kind": "receipts", "receipts": ["3", "4"] } }"#,
    )
    .unwrap();
    assert_eq!(selected.action, ChangeAction::Delete);
    assert_eq!(
        selected.target,
        ChangeTarget::Receipts {
            receipts: vec![Receipt::new(3).unwrap(), Receipt::new(4).unwrap()]
        }
    );
    let matching: NotificationChange = from_str(
        r#"{ "action": "markRead", "target": { "kind": "matching",
             "filter": { "status": "unread" }, "through": "9" } }"#,
    )
    .unwrap();
    assert!(matches!(matching.target, ChangeTarget::Matching { .. }));
    // Receipts are canonical strings, never numbers; unknown target fields are refused.
    assert!(
        from_str::<NotificationChange>(
            r#"{ "action": "delete", "target": { "kind": "receipts", "receipts": [3] } }"#
        )
        .is_err()
    );
    assert!(
        from_str::<NotificationChange>(
            r#"{ "action": "delete", "target": { "kind": "receipts", "receipts": ["3"], "all": true } }"#
        )
        .is_err()
    );
    assert!(
        from_str::<NotificationChange>(
            r#"{ "action": "wipe", "target": { "kind": "receipts", "receipts": ["3"] } }"#
        )
        .is_err()
    );
    assert_eq!(
        wire(ChangeOutcome {
            affected: 2,
            complete: false
        }),
        serde_json::json!({ "affected": 2, "complete": false })
    );
    for (value, expected) in [
        (wire(CenterStatus::Dismissed), "dismissed"),
        (wire(CenterStatus::Earlier), "earlier"),
        (wire(Retention::Seven), "seven"),
        (wire(Retention::Thirty), "thirty"),
        (wire(CenterKind::ReadyToReview), "readyToReview"),
        (wire(ChangeAction::MarkUnread), "markUnread"),
        (wire(InputField::Selection), "selection"),
        (wire(InputField::Name), "name"),
    ] {
        assert_eq!(value, serde_json::json!(expected));
    }
}

fn popup_sample() -> PopupView {
    PopupView {
        id: PopupId::Notification(Receipt::new(9_007_199_254_740_993).unwrap()),
        priority: PriorityView::P1,
        kind: PopupKind::Question,
        provider: ProviderView::Claude,
        project: Some("klauvie".to_owned()),
        limit: None,
        more: 2,
    }
}

fn limit_popup_sample() -> PopupView {
    PopupView {
        id: PopupId::Limit(5),
        priority: PriorityView::P2,
        kind: PopupKind::LimitWarning,
        provider: ProviderView::Codex,
        project: None,
        limit: Some(LimitNoticeView {
            kind: LimitKind::LimitWarning,
            provider: ProviderView::Codex,
            account: Some(2),
            period_minutes: 300,
            used: 9150,
            resets_at: Some(Millis::new(1_766_500_000_000).unwrap()),
        }),
        more: 0,
    }
}

fn usage_sample() -> UsageView {
    let at = |value| Millis::new(value).unwrap();
    UsageView {
        revision: Revision(UNSAFE_IN_JS),
        notices: true,
        providers: vec![
            ProviderUsageView {
                provider: ProviderView::Claude,
                accounts: Vec::new(),
                gap: Some(UsageGap::NotConnected),
            },
            ProviderUsageView {
                provider: ProviderView::Codex,
                accounts: vec![AccountUsageView {
                    number: 1,
                    read_at: at(1_766_490_000_000),
                    windows: vec![
                        UsageWindowView {
                            period_minutes: 300,
                            used: 8250,
                            resets_at: Some(at(1_766_500_000_000)),
                            read_at: at(1_766_490_000_000),
                        },
                        UsageWindowView {
                            period_minutes: 10_080,
                            used: 3600,
                            resets_at: None,
                            read_at: at(1_766_490_000_000),
                        },
                    ],
                }],
                gap: None,
            },
        ],
    }
}

#[test]
fn usage_json_matches_the_shared_samples() {
    matches_sample("usage", &usage_sample());
    matches_sample("popup-limit", &limit_popup_sample());
}

#[test]
fn a_popup_id_is_a_receipt_or_a_limit_and_nothing_else() {
    for text in ["12", "limit-5"] {
        assert_eq!(PopupId::parse(text).unwrap().to_string(), text);
    }
    for text in [
        "",
        "0",
        "-1",
        "05",
        "limit-",
        "limit-0",
        "limit--5",
        "limit-05",
        "LIMIT-5",
        "limit-5 ",
        "limit-99999999999999999999",
    ] {
        assert!(PopupId::parse(text).is_err(), "{text:?}");
    }
    assert!(
        serde_json::from_str::<PopupId>("5").is_err(),
        "a number is no id"
    );
}

#[test]
fn popup_json_matches_the_shared_sample() {
    matches_sample("popup", &popup_sample());
}

#[test]
fn a_popup_carries_no_provider_content() {
    let json = serde_json::to_value(popup_sample()).unwrap();
    let mut keys: Vec<&str> = json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "id", "kind", "limit", "more", "priority", "project", "provider"
        ]
    );
    assert_eq!(json["id"], "9007199254740993");
}

fn sample_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/contract/{name}.sample.json"))
}

#[test]
fn dashboard_json_matches_the_shared_sample() {
    matches_sample("dashboard", &sample());
}

#[test]
fn session_notifications_json_matches_the_shared_sample() {
    matches_sample("session-notifications", &drawer_sample());
}

fn matches_sample(name: &str, value: &impl serde::Serialize) {
    let mut json = serde_json::to_string_pretty(value).unwrap();
    json.push('\n');
    let path = sample_path(name);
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
fn first_setup_matches_the_shared_samples() {
    matches_sample(
        "onboarding",
        &OnboardingView {
            status: OnboardingStatusView::Interrupted,
            step: OnboardingStepView::Verification,
            skipped: vec![OnboardingStepView::Preferences],
            newer_available: false,
        },
    );
    matches_sample(
        "environment",
        &EnvironmentView {
            claude_code: PresenceView::Found,
            claude_code_extension: PresenceView::Found,
            codex: PresenceView::NotFound,
            codex_extension: PresenceView::Undetermined,
            vs_code: PresenceView::Found,
            bridge: BridgeView::Outdated,
            bridge_targets: vec![
                BridgeTargetView {
                    editor: EditorView::Stable,
                    state: BridgeView::Outdated,
                },
                BridgeTargetView {
                    editor: EditorView::Insiders,
                    state: BridgeView::Missing,
                },
            ],
            configurations: vec![FoundConfigurationView {
                provider: ProviderView::Claude,
                configuration_id: "a".repeat(64),
                scope: ScopeView::User,
                hooks: HookView::Installed,
            }],
            unreadable: vec![ProviderView::Codex],
        },
    );
}

#[test]
fn first_setup_values_keep_their_wire_names() {
    use serde_json::{from_str, json};
    for (step, name) in [
        (OnboardingStepView::Welcome, "welcome"),
        (OnboardingStepView::Preferences, "preferences"),
        (OnboardingStepView::Providers, "providers"),
        (OnboardingStepView::Connections, "connections"),
        (OnboardingStepView::ProviderApproval, "providerApproval"),
        (OnboardingStepView::Verification, "verification"),
        (OnboardingStepView::Celebration, "celebration"),
    ] {
        assert_eq!(wire(step), json!(name));
        let advance = format!(r#"{{ "kind": "advance", "from": "{name}" }}"#);
        assert_eq!(
            from_str::<OnboardingChange>(&advance).unwrap(),
            OnboardingChange::Advance { from: step }
        );
        let skip = format!(r#"{{ "kind": "skipStep", "from": "{name}" }}"#);
        assert_eq!(
            from_str::<OnboardingChange>(&skip).unwrap(),
            OnboardingChange::SkipStep { from: step }
        );
    }
    for (kind, change) in [
        ("start", OnboardingChange::Start {}),
        ("skipAll", OnboardingChange::SkipAll {}),
        ("complete", OnboardingChange::Complete {}),
        ("restart", OnboardingChange::Restart {}),
    ] {
        let text = format!(r#"{{ "kind": "{kind}" }}"#);
        assert_eq!(from_str::<OnboardingChange>(&text).unwrap(), change);
        let more = format!(r#"{{ "kind": "{kind}", "from": "welcome" }}"#);
        assert!(from_str::<OnboardingChange>(&more).is_err());
    }
    assert!(from_str::<OnboardingChange>(r#"{ "kind": "advance" }"#).is_err());
    assert!(from_str::<OnboardingChange>(r#"{ "kind": "advance", "from": "done" }"#).is_err());

    for (value, expected) in [
        (wire(OnboardingStatusView::NotStarted), "notStarted"),
        (wire(OnboardingStatusView::InProgress), "inProgress"),
        (wire(OnboardingStatusView::Interrupted), "interrupted"),
        (wire(OnboardingStatusView::Completed), "completed"),
        (wire(OnboardingStatusView::Skipped), "skipped"),
        (wire(OnboardingStatusView::NotRequired), "notRequired"),
        (wire(PresenceView::Found), "found"),
        (wire(PresenceView::NotFound), "notFound"),
        (wire(PresenceView::Undetermined), "undetermined"),
        (wire(BridgeView::Current), "current"),
        (wire(BridgeView::Outdated), "outdated"),
        (wire(BridgeView::Missing), "missing"),
        (wire(BridgeView::Undetermined), "undetermined"),
        (wire(HookView::Absent), "absent"),
        (wire(HookView::Installed), "installed"),
        (wire(HookView::Broken), "broken"),
        (wire(HookView::Unreadable), "unreadable"),
    ] {
        assert_eq!(value, json!(expected));
    }
    assert_eq!(
        wire(AppError::OnboardingMoved),
        json!({ "kind": "onboardingMoved" })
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
    assert!(json["sections"]["waiting"]["sessions"][0]["lastSeenAt"].is_i64());
    assert_eq!(json["sections"]["waiting"]["total"], 201);
    assert!(json["sections"].get("last_known").is_none());
    assert_eq!(
        json["sections"]["lastKnown"]["sessions"],
        serde_json::json!([])
    );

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
fn notification_content_is_tagged_and_camel_case() {
    use serde_json::json;
    let question = wire(sample())["notifications"][0]["content"].clone();
    assert_eq!(question["kind"], "questions");
    assert_eq!(question["questions"][0]["multiSelect"], false);
    assert!(question["questions"][0].get("multi_select").is_none());
    assert_eq!(wire(sample())["notifications"][1]["content"], json!(null));
    assert_eq!(
        wire(NotificationContentView::Permission {
            tool: "Bash".into(),
            operation: PermissionOperationView::Command,
            target: None,
            program: Some("git".into()),
            detail: Some("Show the working tree status".into()),
            truncated: true,
        }),
        json!({
            "kind": "permission",
            "tool": "Bash",
            "operation": "command",
            "target": null,
            "program": "git",
            "detail": "Show the working tree status",
            "truncated": true
        })
    );
    for (operation, expected) in [
        (PermissionOperationView::Command, "command"),
        (PermissionOperationView::FileEdit, "fileEdit"),
        (PermissionOperationView::FileRead, "fileRead"),
        (PermissionOperationView::Search, "search"),
        (PermissionOperationView::Other, "other"),
    ] {
        assert_eq!(wire(operation), json!(expected));
    }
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

#[test]
fn drawer_carries_its_session_and_both_lists() {
    let json = serde_json::to_value(drawer_sample()).unwrap();
    assert_eq!(json["revision"], "9007199254740993");
    assert_eq!(json["sessionId"], "session-question");
    assert_eq!(json["active"][0]["receipt"], "9223372036854775807");
    assert_eq!(json["dismissed"][0]["receipt"], "7");
    assert_eq!(json["dismissedTotal"], 51);
    assert_eq!(json["moreDismissed"], true);
    let mut missing = drawer_sample();
    missing.session = None;
    assert!(serde_json::to_value(missing).unwrap()["session"].is_null());
}

/// The inputs the front end sends. Unknown or snake_case fields are refused.
#[test]
fn inputs_deserialize_from_their_wire_names() {
    use serde_json::from_str;
    for (text, filter) in [
        ("\"all\"", ProviderFilter::All),
        ("\"claude\"", ProviderFilter::Claude),
        ("\"codex\"", ProviderFilter::Codex),
    ] {
        assert_eq!(from_str::<ProviderFilter>(text).unwrap(), filter);
    }
    for (text, section) in [
        ("\"waiting\"", SectionKind::Waiting),
        ("\"review\"", SectionKind::Review),
        ("\"activity\"", SectionKind::Activity),
        ("\"lastKnown\"", SectionKind::LastKnown),
        ("\"other\"", SectionKind::Other),
    ] {
        assert_eq!(from_str::<SectionKind>(text).unwrap(), section);
    }
    assert_eq!(
        from_str::<NotificationList>("\"active\"").unwrap(),
        NotificationList::Active
    );
    assert_eq!(
        from_str::<NotificationList>("\"dismissed\"").unwrap(),
        NotificationList::Dismissed
    );
    assert!(from_str::<SectionKind>("\"last_known\"").is_err());
    assert!(from_str::<ProviderFilter>("\"Claude\"").is_err());

    let session: SessionRef =
        from_str(r#"{ "provider": "codex", "sessionId": "session-ready" }"#).unwrap();
    assert_eq!(
        session,
        SessionRef {
            provider: ProviderView::Codex,
            session_id: "session-ready".into(),
        }
    );
    assert!(from_str::<SessionRef>(r#"{ "provider": "codex", "session_id": "x" }"#).is_err());
    assert!(
        from_str::<SessionRef>(r#"{ "provider": "codex", "sessionId": "x", "path": "C:\\" }"#)
            .is_err()
    );

    // A forget names one session or the whole finished history, nothing else.
    assert_eq!(
        from_str::<ForgetTarget>(
            r#"{ "kind": "session", "session": { "provider": "claude", "sessionId": "x" } }"#
        )
        .unwrap(),
        ForgetTarget::Session {
            session: SessionRef {
                provider: ProviderView::Claude,
                session_id: "x".into(),
            }
        }
    );
    assert_eq!(
        from_str::<ForgetTarget>(r#"{ "kind": "history" }"#).unwrap(),
        ForgetTarget::History {}
    );
    assert!(from_str::<ForgetTarget>(r#"{ "kind": "history", "all": true }"#).is_err());
    assert!(from_str::<ForgetTarget>(r#"{ "kind": "everything" }"#).is_err());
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
        (wire(ProviderFilter::All), json!("all")),
        (wire(ProviderFilter::Claude), json!("claude")),
        (wire(ProviderFilter::Codex), json!("codex")),
        (wire(SectionKind::Waiting), json!("waiting")),
        (wire(SectionKind::Review), json!("review")),
        (wire(SectionKind::Activity), json!("activity")),
        (wire(SectionKind::LastKnown), json!("lastKnown")),
        (wire(SectionKind::Other), json!("other")),
        (wire(NotificationList::Active), json!("active")),
        (wire(NotificationList::Dismissed), json!("dismissed")),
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
        (wire(AgentStateView::Stopped), json!({ "kind": "stopped" })),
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
        (
            wire(AppError::InvalidInput {
                field: InputField::Session,
            }),
            json!({ "kind": "invalidInput", "field": "session" }),
        ),
        (wire(AppError::Storage), json!({ "kind": "storage" })),
        (wire(AppError::Internal), json!({ "kind": "internal" })),
    ] {
        assert_eq!(value, expected);
    }
}
