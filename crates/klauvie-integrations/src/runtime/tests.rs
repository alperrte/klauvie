use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use klauvie_adapters::{configuration_from_argument, encode_observation, parse_hook};
use klauvie_core::{NotificationPriority, SignalEvidence};
use klauvie_domain::{
    AgentState, AttentionKind, EventIdentity, EventKind, NormalizedEvent, ProviderEventId,
    SessionId, WorkspaceId,
};
use klauvie_ipc::{Ack, HEALTH_PROBE};
use klauvie_storage::SCHEMA_VERSION;

use super::*;
use crate::{ConnectionHealth, ReceiverHealth, Scope, Submission};

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path().join("data");
    (temp, directory)
}

fn configuration() -> ConfigurationId {
    configuration_from_argument(&"a".repeat(64)).unwrap()
}

fn host(path: &Path) -> Box<RuntimeHost> {
    let trust = PanelTrust::approve(
        Provider::Claude,
        configuration(),
        vec![
            PanelCapability::Stop,
            PanelCapability::ClaudePermissionRequest,
        ],
        true,
    )
    .unwrap();
    let Launch::Host(host) = RuntimeHost::launch_portable(path, vec![trust]).unwrap() else {
        panic!("expected instance ownership");
    };
    host
}

fn receiver(host: &RuntimeHost) -> &PersistentEventReceiver {
    &host.running.as_ref().unwrap().receiver
}

fn executor() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn event(id: &str, kind: EventKind, sequence: Option<u64>) -> NormalizedEvent {
    NormalizedEvent {
        provider: Provider::Claude,
        session_id: Some(SessionId::new(id).unwrap()),
        metadata: klauvie_domain::SessionMetadata {
            configuration: Some(configuration()),
            workspace: Some(WorkspaceId::new("synthetic-workspace").unwrap()),
        },
        kind,
        identity: EventIdentity::Missing,
        received_at: SystemTime::now(),
        trusted_occurred_at: None,
        trusted_sequence: sequence,
        turn: None,
        agents: Default::default(),
    }
}

fn submit(host: &RuntimeHost, event: NormalizedEvent, evidence: SignalEvidence) -> Submission {
    receiver(host)
        .coordinator()
        .submit(event, evidence)
        .unwrap()
}

fn until(mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "condition did not become ready");
        thread::sleep(Duration::from_millis(5));
    }
}

fn wire(provider: Provider) -> Vec<u8> {
    let mut body = parse_hook(
        provider,
        br#"{"hook_event_name":"Stop","session_id":"synthetic-panel"}"#,
    )
    .unwrap();
    body.configuration = Some(configuration());
    encode_observation(&body).unwrap()
}

#[test]
fn empty_start_applies_v3_before_receiver_and_instance_is_exclusive() {
    let (_temp, path) = fixture();
    let mut first = host(&path);
    assert_eq!(first.health().sqlite, StorageHealth::Healthy);
    assert_eq!(first.health().phase, RuntimePhase::Degraded);
    assert_eq!(
        first.health().ipc,
        IpcHealth::Unavailable {
            cause: io::ErrorKind::Unsupported
        }
    );
    assert!(matches!(
        RuntimeHost::launch_portable(&path, vec![]).unwrap(),
        Launch::FocusExistingInstance
    ));
    let same = path.parent().unwrap().canonicalize().unwrap().join("data");
    assert!(matches!(
        RuntimeHost::launch_portable(same, vec![]).unwrap(),
        Launch::FocusExistingInstance
    ));
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    let version: i64 = raw
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION);
    drop(raw);
    let runtime = executor();
    let snapshot = runtime.block_on(first.snapshot(None, None, None)).unwrap();
    assert!(snapshot.sessions.records.is_empty() && snapshot.notifications.records.is_empty());
    assert_eq!(
        first
            .handle_intent(HostIntent::HideDashboardToTray)
            .unwrap(),
        None
    );
    assert!(matches!(
        first.handle_intent(HostIntent::ExitKlauvie).unwrap(),
        Some(ShutdownOutcome::Stopped(_))
    ));
    drop(first);
    assert!(host(&path).running.is_some());
}

#[test]
fn simultaneous_launches_admit_one_host_and_one_focus_request() {
    let (_temp, path) = fixture();
    drop(Storage::open(&path).unwrap());
    let barrier = std::sync::Barrier::new(2);
    let results = thread::scope(|scope| {
        let launch = || {
            barrier.wait();
            RuntimeHost::launch_portable(&path, Vec::new()).unwrap()
        };
        let a = scope.spawn(launch);
        let b = scope.spawn(launch);
        [a.join().unwrap(), b.join().unwrap()]
    });
    let mut focus = 0;
    for result in results {
        match result {
            Launch::Host(mut host) => {
                assert!(host.running.is_some());
                assert!(matches!(
                    host.shutdown().unwrap(),
                    ShutdownOutcome::Stopped(_)
                ));
            }
            Launch::FocusExistingInstance => focus += 1,
        }
    }
    assert_eq!(focus, 1);
}

#[test]
fn runtime_starts_with_historical_v1_and_v2_databases() {
    const V1: &str = include_str!("../../../klauvie-storage/migrations/001_initial.sql");
    const V2: &str = include_str!("../../../klauvie-storage/migrations/002_session_watermarks.sql");
    for version in [1, 2] {
        let (_temp, path) = fixture();
        drop(Storage::open(&path).unwrap());
        let file = path.join("klauvie.db");
        fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&file)
            .unwrap();
        let db = rusqlite::Connection::open(&file).unwrap();
        db.execute_batch("PRAGMA auto_vacuum=INCREMENTAL;").unwrap();
        db.execute_batch(V1).unwrap();
        db.execute_batch(
            "PRAGMA application_id=1263288661; PRAGMA user_version=1;
            INSERT INTO schema_migrations VALUES (1); INSERT INTO settings VALUES (1, 30);",
        )
        .unwrap();
        if version == 2 {
            db.execute_batch(V2).unwrap();
            db.execute_batch("PRAGMA user_version=2; INSERT INTO schema_migrations VALUES (2);")
                .unwrap();
        }
        drop(db);
        let mut runtime = self::host(&path);
        assert!(
            runtime.health().startup_error.is_none(),
            "{:?}",
            runtime.health()
        );
        assert_eq!(runtime.health().sqlite, StorageHealth::Healthy);
        runtime.shutdown().unwrap();
        let storage = Storage::open(&path).unwrap();
        assert_eq!(
            storage.retention_days().unwrap(),
            klauvie_storage::RetentionDays::Thirty
        );
        assert_eq!(storage.quarantined_recovery_count().unwrap(), 1);
    }
}

#[test]
fn watch_coalesces_multiple_commits_and_millis_handles_negative_subunits() {
    assert_eq!(
        UnixMillis::try_from(UNIX_EPOCH - Duration::from_micros(1)).unwrap(),
        UnixMillis(-1)
    );
    assert_eq!(
        UnixMillis::try_from(UNIX_EPOCH - Duration::from_micros(1_001)).unwrap(),
        UnixMillis(-2)
    );
    assert_eq!(
        UnixMillis::try_from(UNIX_EPOCH + Duration::from_micros(1_999)).unwrap(),
        UnixMillis(1)
    );
    let (_temp, path) = fixture();
    let mut host = host(&path);
    let runtime = executor();
    runtime.block_on(async {
        let mut watch = host.subscribe();
        let base = *watch.borrow_and_update();
        for index in 0..24 {
            let fixture = event(&format!("revision-fixture-{index}"), EventKind::Stop, None);
            assert_eq!(
                submit(&host, fixture, SignalEvidence::LiveVerified)
                    .result()
                    .await
                    .unwrap(),
                Ack::Durable
            );
        }
        let latest = *watch.borrow_and_update();
        assert!(latest >= base + 24);
        let snapshot = host.snapshot(None, None, None).await.unwrap();
        assert!(snapshot.revision >= latest);
        assert_eq!(snapshot.notifications.records.len(), 24);
        assert_eq!(snapshot.sessions.records.len(), 24);
    });
    host.shutdown().unwrap();
}

#[test]
fn deleting_notifications_leaves_sessions_and_drops_the_live_alert() {
    let (_temp, path) = fixture();
    let mut host = host(&path);
    let runtime = executor();
    runtime.block_on(async {
        for id in ["a", "b"] {
            submit(
                &host,
                event(id, EventKind::Attention(AttentionKind::Permission), Some(7)),
                SignalEvidence::LiveVerified,
            )
            .result()
            .await
            .unwrap();
        }
        let before = host.snapshot(None, None, None).await.unwrap();
        let center = host
            .notification_center(Default::default(), 50)
            .await
            .unwrap();
        assert_eq!(center.total, 2);
        assert_eq!(center.totals.unread, 2);
        let receipts: Vec<i64> = center
            .entries
            .iter()
            .map(|entry| entry.notification.receipt_order)
            .collect();

        let outcome = host
            .change_notifications(BulkAction::Delete, BulkTarget::Receipts(vec![receipts[0]]))
            .await
            .unwrap();
        assert_eq!(
            (outcome.affected, outcome.removed.clone()),
            (1, vec![receipts[0]])
        );

        // The deleted notification no longer pops up; the other one still does.
        let alert = host.next_live_notification().unwrap();
        assert_eq!(alert.receipt_order as i64, receipts[1]);
        assert!(host.next_live_notification().is_none());

        let after = host.snapshot(None, None, None).await.unwrap();
        assert!(after.revision > before.revision, "views must refresh");
        assert_eq!(after.sessions.records, before.sessions.records);
        assert_eq!(after.notifications.records.len(), 1);
        let projects = host.notification_projects().await.unwrap();
        assert!(projects.is_empty() || projects.iter().all(|p| p.notifications <= 1));
    });
    host.shutdown().unwrap();
}

#[test]
fn renaming_a_session_refreshes_views_and_survives_new_events() {
    let (_temp, path) = fixture();
    let mut host = host(&path);
    executor().block_on(async {
        submit(
            &host,
            event(
                "a",
                EventKind::Attention(AttentionKind::Permission),
                Some(1),
            ),
            SignalEvidence::LiveVerified,
        )
        .result()
        .await
        .unwrap();
        let before = host.snapshot(None, None, None).await.unwrap();
        let label = &session(&before, "a").label;
        assert_eq!((label.ordinal, label.name.as_ref()), (Some(1), None));

        let key = session(&before, "a").key.clone();
        let name = klauvie_domain::SessionName::new("Ödeme akışı").unwrap();
        let rename = |name: Option<klauvie_domain::SessionName>, session: SessionKey| {
            host.maintenance(MaintenanceAction::RenameSession { session, name })
        };
        assert_eq!(
            rename(Some(name.clone()), key.clone()).await.unwrap(),
            MaintenanceResult::SessionRenamed(true)
        );
        let mut missing = key.clone();
        missing.session_id = SessionId::new("missing").unwrap();
        assert_eq!(
            rename(Some(name.clone()), missing).await.unwrap(),
            MaintenanceResult::SessionRenamed(false)
        );
        let after = host.snapshot(None, None, None).await.unwrap();
        assert!(after.revision > before.revision, "views must refresh");

        // A newer provider event rewrites the session but never the user's name.
        submit(
            &host,
            event("a", EventKind::Stop, Some(2)),
            SignalEvidence::LiveVerified,
        )
        .result()
        .await
        .unwrap();
        let later = host.snapshot(None, None, None).await.unwrap();
        assert_eq!(session(&later, "a").label.name.as_ref(), Some(&name));
        assert_eq!(session(&later, "a").label.ordinal, Some(1));
    });
    host.shutdown().unwrap();
}

#[test]
fn hiding_keeps_data_and_forgetting_history_spares_live_sessions() {
    let (_temp, path) = fixture();
    let mut host = host(&path);
    executor().block_on(async {
        submit(
            &host,
            event("live", EventKind::Stop, Some(1)),
            SignalEvidence::LiveVerified,
        )
        .result()
        .await
        .unwrap();
        // Not verified: its state stays unknown, so it belongs to the history list.
        submit(
            &host,
            event("past", EventKind::Stop, Some(1)),
            SignalEvidence::ObservedOnly,
        )
        .result()
        .await
        .unwrap();
        let before = committed(&host, &["live", "past"]).await;
        let live = session(&before, "live").key.clone();
        let past = session(&before, "past").key.clone();

        assert_eq!(
            host.maintenance(MaintenanceAction::HideSession {
                session: live.clone()
            })
            .await
            .unwrap(),
            MaintenanceResult::SessionHidden(true)
        );
        let hidden = host.snapshot(None, None, None).await.unwrap();
        assert!(hidden.revision > before.revision, "views must refresh");

        // A live session is never forgotten, even when named directly.
        let MaintenanceResult::Forgotten { step, .. } = host
            .maintenance(MaintenanceAction::Forget(Some(
                klauvie_storage::ForgetScope::Session(live.clone()),
            )))
            .await
            .unwrap()
        else {
            panic!("forget result");
        };
        assert!(step.removed_sessions.is_empty());

        let mut scope = None;
        let mut removed = Vec::new();
        loop {
            let MaintenanceResult::Forgotten { scope: next, step } = host
                .maintenance(MaintenanceAction::Forget(scope.take()))
                .await
                .unwrap()
            else {
                panic!("forget result");
            };
            removed.extend(step.removed_sessions);
            if !step.more {
                break;
            }
            scope = Some(next);
        }
        assert_eq!(removed, std::slice::from_ref(&past));
        let after = host.snapshot(None, None, None).await.unwrap();
        assert!(after.sessions.records.iter().any(|item| item.key == live));
        assert!(!after.sessions.records.iter().any(|item| item.key == past));
    });
    host.shutdown().unwrap();
}

#[test]
fn recovery_preserves_state_watermarks_and_pending_without_replaying_live_alerts() {
    let (_temp, path) = fixture();
    let mut first = host(&path);
    let runtime = executor();
    let future_second = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 120;
    let precise = UNIX_EPOCH + Duration::from_secs(future_second) + Duration::from_micros(123_999);
    let expected_millis = UnixMillis(future_second as i64 * 1000 + 123);
    runtime.block_on(async {
        let attention = event(
            "a",
            EventKind::Attention(AttentionKind::Permission),
            Some(7),
        );
        assert_eq!(
            submit(&first, attention, SignalEvidence::LiveVerified)
                .result()
                .await
                .unwrap(),
            Ack::Durable
        );
        let read = first.next_live_notification().unwrap().receipt_order as i64;
        assert_eq!(
            first
                .maintenance(MaintenanceAction::MarkRead {
                    receipt: read,
                    at: precise
                })
                .await
                .unwrap(),
            MaintenanceResult::NotificationChanged(true)
        );
        for id in ["b", "c"] {
            assert_eq!(
                submit(
                    &first,
                    event(id, EventKind::Stop, Some(1)),
                    SignalEvidence::LiveVerified
                )
                .result()
                .await
                .unwrap(),
                Ack::Durable
            );
        }
        // SessionEnd is no panel capability, so the trust gate commits it as observed only.
        assert_eq!(
            submit(
                &first,
                event("c", EventKind::SessionEnd, Some(2)),
                SignalEvidence::LiveVerified
            )
            .result()
            .await
            .unwrap(),
            Ack::Queued
        );
        first.next_live_notification().unwrap();
        let dismissed = first.next_live_notification().unwrap().receipt_order as i64;
        first
            .maintenance(MaintenanceAction::Dismiss {
                receipt: dismissed,
                at: precise,
            })
            .await
            .unwrap();
    });
    first.shutdown().unwrap();
    drop(first);
    let mut restored = host(&path);
    runtime.block_on(async {
        assert_eq!(
            restored.take_silent_pending_summary(),
            Some(SilentPendingSummary { count: 2 })
        );
        assert_eq!(restored.take_silent_pending_summary(), None);
        assert!(restored.next_live_notification().is_none());
        let recovered = restored.snapshot(None, None, None).await.unwrap();
        assert_eq!(recovered.sessions.records.len(), 3);
        assert!(
            recovered
                .sessions
                .records
                .iter()
                .all(|entry| entry.freshness == SessionFreshness::LastKnown)
        );
        let old = recovered
            .sessions
            .records
            .iter()
            .find(|entry| entry.key.session_id.as_str() == "a")
            .unwrap();
        assert_eq!(
            old.state,
            AgentState::NeedsAttention(AttentionKind::Permission)
        );
        let observed_end = recovered
            .sessions
            .records
            .iter()
            .find(|entry| entry.key.session_id.as_str() == "c")
            .unwrap();
        assert_eq!(
            observed_end.lifecycle,
            klauvie_domain::SessionLifecycle::Observed
        );
        assert_eq!(
            recovered.notifications.records[0].priority,
            NotificationPriority::P1
        );
        assert_eq!(
            recovered.notifications.records[0].read_at,
            Some(expected_millis)
        );
        assert_eq!(
            recovered.notifications.records[1].priority,
            NotificationPriority::P2
        );
        let all = restored
            .snapshot(None, None, Some(NotificationHistoryFilter::default()))
            .await
            .unwrap();
        assert_eq!(all.notifications.records[0].dismissed_at, None);
        let dismissed = all
            .notifications
            .records
            .iter()
            .find(|notice| notice.dismissed_at.is_some())
            .unwrap();
        assert_eq!(dismissed.dismissed_at, Some(expected_millis));
        assert_eq!(dismissed.read_at, None);

        for sequence in [Some(7), None] {
            assert_eq!(
                submit(
                    &restored,
                    event("a", EventKind::Stop, sequence),
                    SignalEvidence::LiveVerified
                )
                .result()
                .await
                .unwrap(),
                Ack::Durable
            );
        }
        let stale = restored.snapshot(None, None, None).await.unwrap();
        assert!(
            stale
                .sessions
                .records
                .iter()
                .all(|entry| entry.freshness == SessionFreshness::LastKnown)
        );
        assert!(restored.next_live_notification().is_none());
        assert_eq!(
            submit(
                &restored,
                event("a", EventKind::Stop, Some(8)),
                SignalEvidence::LiveVerified
            )
            .result()
            .await
            .unwrap(),
            Ack::Durable
        );
        let live = restored.snapshot(None, None, None).await.unwrap();
        let live: Vec<_> = live
            .sessions
            .records
            .iter()
            .filter(|entry| entry.freshness == SessionFreshness::LiveVerified)
            .collect();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].key.session_id.as_str(), "a");
        assert_eq!(live[0].state, AgentState::ReadyToReview);
    });
    restored.shutdown().unwrap();
}

#[test]
fn health_probe_unverified_delivery_and_approved_panel_are_distinct() {
    let (_temp, path) = fixture();
    let mut host = host(&path);
    let runtime = executor();
    runtime.block_on(async {
        let receiver = receiver(&host);
        assert_eq!(
            receiver
                .accept_authenticated(HEALTH_PROBE, SystemTime::now())
                .await
                .unwrap()
                .0,
            Ack::Healthy
        );
        assert_eq!(host.health().claude, ProviderHealth::Configured);
        assert_eq!(host.health().codex, ProviderHealth::Unknown);
        assert_eq!(
            receiver
                .accept_authenticated(&wire(Provider::Codex), SystemTime::now())
                .await
                .unwrap()
                .0,
            Ack::Queued
        );
        assert_eq!(
            host.health().codex,
            ProviderHealth::AuthenticatedLocalTransport
        );
        assert!(host.capability_verified(
            Provider::Claude,
            &configuration(),
            PanelCapability::Stop
        ));
        assert!(!host.capability_verified(
            Provider::Claude,
            &configuration(),
            PanelCapability::ClaudeAskUserQuestion
        ));
        assert_eq!(
            receiver
                .accept_authenticated(&wire(Provider::Claude), SystemTime::now())
                .await
                .unwrap()
                .0,
            Ack::Durable
        );
        assert_eq!(host.health().claude, ProviderHealth::VerifiedPanelDelivery);
    });
    host.shutdown().unwrap();
    let storage = Storage::open(path).unwrap();
    assert_eq!(storage.events_after(None, None, 10).unwrap().len(), 2);
    assert_eq!(storage.pending_notification_count().unwrap(), 1);
}

#[test]
fn revision_reconciles_a_lost_ack_and_a_commit_after_snapshot() {
    let (_temp, path) = fixture();
    let mut host = host(&path);
    let runtime = executor();
    runtime.block_on(async {
        let mut watch = host.subscribe();
        let before = host.snapshot(None, None, None).await.unwrap();
        let mut stop = event("lost-ack", EventKind::Stop, None);
        stop.identity =
            EventIdentity::TrustedProvider(ProviderEventId::new("synthetic-event").unwrap());
        drop(submit(&host, stop.clone(), SignalEvidence::LiveVerified));
        assert_eq!(
            submit(&host, stop, SignalEvidence::LiveVerified)
                .result()
                .await
                .unwrap(),
            Ack::DurableDuplicate
        );
        assert!(watch.has_changed().unwrap());
        assert!(*watch.borrow_and_update() > before.revision);
        let reconciled = host.snapshot(None, None, None).await.unwrap();
        assert!(reconciled.revision > before.revision);
        assert_eq!(reconciled.notifications.records.len(), 1);
        assert!(host.next_live_notification().is_some());
        assert!(host.next_live_notification().is_none());
    });
    host.shutdown().unwrap();
    drop(host);
    let restored = self::host(&path);
    let data = runtime
        .block_on(restored.snapshot(None, None, None))
        .unwrap();
    assert_eq!(data.notifications.records.len(), 1);
    assert!(restored.next_live_notification().is_none());
}

#[test]
fn critical_startup_retry_preserves_bytes_and_reopens_repaired_fixture() {
    let (_temp, path) = fixture();
    drop(Storage::open(&path).unwrap());
    let file = path.join("klauvie.db");
    let original = fs::read(&file).unwrap();
    let corrupt = b"synthetic damaged database header";
    fs::write(&file, corrupt).unwrap();
    let mut host = host(&path);
    assert!(host.running.is_none());
    assert_eq!(host.health().phase, RuntimePhase::Degraded);
    assert!(matches!(
        host.health().sqlite,
        StorageHealth::ManualRetryRequired(_)
    ));
    assert_eq!(host.health().ipc, IpcHealth::Disconnected);
    assert!(host.retry().is_err());
    assert_eq!(fs::read(&file).unwrap(), corrupt);
    fs::write(&file, original).unwrap();
    host.retry().unwrap();
    assert_eq!(host.health().sqlite, StorageHealth::Healthy);
    assert!(host.running.is_some());
    host.shutdown().unwrap();
}

#[test]
fn sqlite_busy_recovers_but_schema_failure_refuses_future_durable_acks() {
    let (_temp, path) = fixture();
    let mut host = host(&path);
    let runtime = executor();
    until(|| receiver(&host).coordinator().status().maintenance_cycles > 0);
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    raw.execute_batch("BEGIN IMMEDIATE;").unwrap();
    runtime.block_on(async {
        let stop = wire(Provider::Claude);
        assert_eq!(
            receiver(&host)
                .accept_authenticated(&stop, SystemTime::now())
                .await
                .unwrap_err(),
            PipelineError::Storage(StorageError::Busy)
        );
        assert_eq!(
            host.health().sqlite,
            StorageHealth::Busy(StorageError::Busy)
        );
        raw.execute_batch("ROLLBACK;").unwrap();
        assert_eq!(
            receiver(&host)
                .accept_authenticated(&stop, SystemTime::now())
                .await
                .unwrap()
                .0,
            Ack::Durable
        );
        assert_eq!(host.health().sqlite, StorageHealth::Healthy);
        assert!(receiver(&host).coordinator().status().last_error.is_some());
        raw.execute("DROP TABLE notifications", []).unwrap();
        assert!(host.snapshot(None, None, None).await.is_err());
        assert!(matches!(
            host.health().sqlite,
            StorageHealth::ManualRetryRequired(_)
        ));
        assert!(
            receiver(&host)
                .accept_authenticated(&stop, SystemTime::now())
                .await
                .is_err()
        );
    });
    drop(raw);
    assert!(host.retry().is_err());
    assert!(path.join("klauvie.db").is_file());
}

#[test]
fn shutdown_drains_priority_and_normal_work_then_data_delete_checks_other_connections() {
    let (_temp, path) = fixture();
    let mut host = host(&path);
    let runtime = executor();
    assert_eq!(
        Storage::delete_all_local_data(&path, DeleteConsent::Confirmed),
        Err(StorageError::Busy)
    );
    let p3 = submit(
        &host,
        event("normal", EventKind::UserInputRequested, None),
        SignalEvidence::ObservedOnly,
    );
    let p1 = submit(
        &host,
        event("p1", EventKind::Attention(AttentionKind::Question), None),
        SignalEvidence::LiveVerified,
    );
    let p2 = submit(
        &host,
        event("p2", EventKind::Stop, None),
        SignalEvidence::LiveVerified,
    );
    let ShutdownOutcome::Stopped(status) = host.shutdown().unwrap() else {
        panic!("writer still draining");
    };
    assert_eq!(status.pending_important_events, 0);
    assert_eq!(status.durable_important_events, 2);
    assert_eq!(status.abandoned_normal_events, 0);
    assert_eq!(runtime.block_on(p3.result()).unwrap(), Ack::Queued);
    for important in [p1, p2] {
        assert_eq!(runtime.block_on(important.result()).unwrap(), Ack::Durable);
    }
    let storage = Storage::open(&path).unwrap();
    assert_eq!(storage.events_after(None, None, 10).unwrap().len(), 3);
    assert_eq!(
        host.delete_all_local_data(DeleteConsent::Unconfirmed),
        Err(StorageError::ApprovalRequired.into())
    );
    assert_eq!(
        host.delete_all_local_data(DeleteConsent::Confirmed),
        Err(StorageError::Busy.into())
    );
    drop(storage);
    assert_eq!(
        Storage::delete_all_local_data(&path, DeleteConsent::Confirmed),
        Err(StorageError::Busy)
    );
    assert!(
        host.delete_all_local_data(DeleteConsent::Confirmed)
            .unwrap()
            >= 1
    );
    assert!(!path.join("klauvie.db").exists());
}

#[test]
fn automatic_and_manual_privacy_cleanup_leave_legacy_copies_quarantined() {
    let (_temp, path) = fixture();
    let storage = Storage::open(&path).unwrap();
    let legacy = path.join("pre-migration-AbCd09.db");
    fs::copy(path.join("klauvie.db"), &legacy).unwrap();
    let original = fs::read(&legacy).unwrap();
    drop(storage);

    let mut host = host(&path);
    assert_eq!(host.health().quarantined_recovery_copies, 1);
    until(|| receiver(&host).coordinator().status().maintenance_cycles > 0);
    let runtime = executor();
    runtime.block_on(async {
        let mut old = event("old-activity", EventKind::UserInputRequested, None);
        old.received_at = SystemTime::now() - Duration::from_secs(10 * 24 * 3600);
        submit(&host, old, SignalEvidence::ObservedOnly)
            .result()
            .await
            .unwrap();
        submit(
            &host,
            event("recent-activity", EventKind::UserInputRequested, None),
            SignalEvidence::ObservedOnly,
        )
        .result()
        .await
        .unwrap();
        submit(
            &host,
            event("barrier", EventKind::Stop, None),
            SignalEvidence::LiveVerified,
        )
        .result()
        .await
        .unwrap();
    });
    // A shutdown flush handles normal activity before restart and its automatic retention pass.
    host.shutdown().unwrap();
    host.retry().unwrap();
    until(|| receiver(&host).coordinator().status().maintenance_cycles > 0);
    let cleared = runtime
        .block_on(host.maintenance(MaintenanceAction::ClearActivity(None)))
        .unwrap();
    assert!(
        matches!(cleared, MaintenanceResult::ActivityCleared { step, .. } if step.removed_events.len() == 1)
    );
    assert_eq!(
        Storage::validate_legacy_recovery_restore(),
        Err(StorageError::UnprovenRecovery)
    );
    assert_eq!(fs::read(&legacy).unwrap(), original);
    host.shutdown().unwrap();
    assert_eq!(
        Storage::open(&path)
            .unwrap()
            .events_after(None, None, 10)
            .unwrap()
            .len(),
        1
    );
    fs::rename(
        path.join("klauvie.db"),
        path.join("synthetic-offline-original"),
    )
    .unwrap();
    assert!(matches!(
        Storage::open(&path),
        Err(StorageError::UnprovenRecovery)
    ));
    assert!(!path.join("klauvie.db").exists());
    assert_eq!(fs::read(legacy).unwrap(), original);
}

#[test]
fn dashboard_overview_keeps_live_sessions_past_the_state_cache() {
    let (_temp, path) = fixture();
    let base = SystemTime::now() - Duration::from_secs(3_600);
    let mut storage = Storage::open(&path).unwrap();
    storage
        .transaction(|tx| {
            for n in 0..205_u64 {
                let at = base + Duration::from_secs(n);
                tx.save_session(&klauvie_domain::Session {
                    key: klauvie_domain::SessionKey {
                        provider: Provider::Claude,
                        session_id: SessionId::new(&format!("seed-{n}")).unwrap(),
                    },
                    metadata: klauvie_domain::SessionMetadata::default(),
                    lifecycle: klauvie_domain::SessionLifecycle::Observed,
                    state: AgentState::ReadyToReview,
                    last_activity: None,
                    last_seen_at: at,
                    state_changed_at: Some(at),
                    agents: Vec::new(),
                })?;
            }
            Ok(())
        })
        .unwrap();
    drop(storage);
    let mut host = host(&path);
    // The startup retention step publishes a revision; let it pass before reading.
    until(|| receiver(&host).coordinator().status().maintenance_cycles > 0);
    let windows = Sections {
        waiting: 200,
        review: 200,
        activity: 50,
        last_known: 200,
        other: 50,
    };
    let runtime = executor();
    runtime.block_on(async {
        let first = host.dashboard_overview(None, windows).await.unwrap();
        let last_known = &first.sections.last_known;
        assert_eq!((last_known.entries.len(), last_known.total), (200, 205));
        assert_eq!(first.sections.review.total, 0);
        assert!(
            last_known
                .entries
                .iter()
                .all(|entry| entry.session.freshness == SessionFreshness::LastKnown)
        );
        // A larger window replaces the first overview and reaches every session.
        let larger = Sections {
            last_known: 400,
            ..windows
        };
        let all = host.dashboard_overview(None, larger).await.unwrap();
        assert_eq!(all.revision, first.revision);
        assert_eq!(all.sections.last_known.entries.len(), 205);

        // More live sessions than the registry keeps state machines for.
        let live = 300_usize;
        assert!(live > klauvie_core::RegistryLimits::default().sessions);
        for n in 0..live {
            let attention = event(
                &format!("live-{n}"),
                EventKind::Attention(AttentionKind::Permission),
                None,
            );
            assert_eq!(
                submit(&host, attention, SignalEvidence::LiveVerified)
                    .result()
                    .await
                    .unwrap(),
                Ack::Durable
            );
        }
        let after = host.dashboard_overview(None, windows).await.unwrap();
        assert!(after.revision > first.revision);
        let waiting = &after.sections.waiting;
        assert_eq!((waiting.entries.len(), waiting.total), (200, 300));
        // The longest-waiting session was the first one evicted from the state cache.
        let oldest = &waiting.entries[0];
        assert_eq!(oldest.session.key.session_id.as_str(), "live-0");
        assert!(
            waiting
                .entries
                .iter()
                .all(|entry| entry.session.freshness == SessionFreshness::LiveVerified)
        );
        assert_eq!(
            oldest.session.state,
            AgentState::NeedsAttention(AttentionKind::Permission)
        );
        assert_eq!(
            (oldest.unread_notifications, oldest.active_notifications),
            (1, 1)
        );
        assert_eq!(after.sections.last_known.total, 205);
        let verified: u64 = after
            .session_counts
            .iter()
            .filter(|count| count.freshness == SessionFreshness::LiveVerified)
            .map(|count| count.count)
            .sum();
        let stored: u64 = after.session_counts.iter().map(|c| c.count).sum();
        assert_eq!((verified, stored), (300, 505));

        // The global list holds the newest notices; the drawer still reaches the oldest one.
        let key = oldest.session.key.clone();
        assert!(!after.notifications.records.is_empty());
        assert!(
            after
                .notifications
                .records
                .iter()
                .all(|notice| notice.session != key)
        );
        let drawer = host
            .session_notifications(key.clone(), 50, 50)
            .await
            .unwrap();
        assert_eq!(drawer.revision, after.revision);
        assert_eq!(
            drawer.session.as_ref().unwrap().freshness,
            SessionFreshness::LiveVerified
        );
        assert_eq!((drawer.active.len(), drawer.active_total), (1, 1));
        assert_eq!((drawer.dismissed.len(), drawer.dismissed_total), (0, 0));
        let receipt = drawer.active[0].receipt_order;
        assert_eq!(
            host.maintenance(MaintenanceAction::Dismiss {
                receipt,
                at: SystemTime::now(),
            })
            .await
            .unwrap(),
            MaintenanceResult::NotificationChanged(true)
        );
        let dismissed = host.session_notifications(key, 50, 50).await.unwrap();
        assert_eq!((dismissed.active_total, dismissed.dismissed_total), (0, 1));
        assert_eq!(dismissed.dismissed[0].receipt_order, receipt);
        assert!(dismissed.dismissed[0].read_at.is_none());

        // The provider filter scopes sections and the notification list, not the counts.
        let claude = host.dashboard_overview(None, windows).await.unwrap();
        let codex = host
            .dashboard_overview(Some(Provider::Codex), windows)
            .await
            .unwrap();
        assert_eq!(codex.provider, Some(Provider::Codex));
        assert_eq!(codex.sections, Sections::default());
        assert!(codex.notifications.records.is_empty());
        assert_eq!(codex.session_counts, claude.session_counts);

        // Invalid windows are the caller's mistake, not a storage failure.
        assert!(matches!(
            host.dashboard_overview(
                None,
                Sections {
                    waiting: 0,
                    ..windows
                }
            )
            .await,
            Err(RuntimeError::Pipeline(PipelineError::Storage(
                StorageError::InvalidInput("overview window")
            )))
        ));
        assert!(matches!(
            host.session_notifications(oldest.session.key.clone(), 0, 50)
                .await,
            Err(RuntimeError::Pipeline(PipelineError::Storage(
                StorageError::InvalidInput("session notification window")
            )))
        ));
        assert_eq!(host.health().sqlite, StorageHealth::Healthy);

        // The existing snapshot keeps its last-seen page and freshness rules.
        let snapshot = host.snapshot(None, None, None).await.unwrap();
        assert_eq!(snapshot.sessions.records.len(), 50);
        assert_eq!(
            snapshot.sessions.records[0].key.session_id.as_str(),
            "live-299"
        );
        assert!(
            snapshot
                .sessions
                .records
                .iter()
                .all(|session| session.freshness == SessionFreshness::LiveVerified)
        );
    });
    host.shutdown().unwrap();
}

fn bare_host(path: &Path) -> Box<RuntimeHost> {
    let Launch::Host(host) = RuntimeHost::launch_portable(path, Vec::new()).unwrap() else {
        panic!("expected instance ownership");
    };
    host
}

fn panel_configuration(root: &Path, name: &str) -> Configuration {
    let directory = root.join(name);
    fs::create_dir(&directory).unwrap();
    Configuration::from_directory(Provider::Claude, Scope::User, &directory).unwrap()
}

fn codex_configuration(root: &Path, name: &str) -> Configuration {
    let directory = root.join(name);
    fs::create_dir(&directory).unwrap();
    Configuration::from_directory(Provider::Codex, Scope::User, &directory).unwrap()
}

fn identity(configuration: &Configuration) -> ConfigurationId {
    ConfigurationId::new(&configuration.wire_id()).unwrap()
}

/// What a successful `HealthCheck` of `configuration` reports.
fn verified(configuration: &Configuration) -> HealthReport {
    HealthReport {
        status: ConnectionHealth::Verified,
        receiver: ReceiverHealth::Authenticated,
        provider_review_may_be_required: false,
        time_limit_outdated: false,
        configuration: crate::health::identity(configuration),
    }
}

async fn approve_stop(host: &mut RuntimeHost, configuration: &Configuration) {
    host.approve_panel_trust(
        configuration,
        PanelSurface::VsCodePanel,
        &[PanelCapability::Stop],
        verified(configuration),
        true,
        SystemTime::now(),
    )
    .await
    .unwrap();
}

fn stop_wire(configuration: &ConfigurationId, session: &str) -> Vec<u8> {
    let hook = format!(r#"{{"hook_event_name":"Stop","session_id":"{session}"}}"#);
    let mut body = parse_hook(Provider::Claude, hook.as_bytes()).unwrap();
    body.configuration = Some(configuration.clone());
    encode_observation(&body).unwrap()
}

async fn deliver(host: &RuntimeHost, configuration: &ConfigurationId, session: &str) -> Ack {
    receiver(host)
        .accept_authenticated(&stop_wire(configuration, session), SystemTime::now())
        .await
        .unwrap()
        .0
}

fn session<'a>(data: &'a DataSnapshot, id: &str) -> &'a SessionSummary {
    data.sessions
        .records
        .iter()
        .find(|entry| entry.key.session_id.as_str() == id)
        .unwrap()
}

/// Observed-only events are normal priority and commit within `NORMAL_FLUSH`.
async fn committed(host: &RuntimeHost, ids: &[&str]) -> DataSnapshot {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let data = host.snapshot(None, None, None).await.unwrap();
        if ids.iter().all(|id| {
            data.sessions
                .records
                .iter()
                .any(|entry| entry.key.session_id.as_str() == *id)
        }) {
            return data;
        }
        assert!(Instant::now() < deadline, "events were not committed");
        thread::sleep(Duration::from_millis(5));
    }
}

fn status<'a>(host: &'a RuntimeHost, configuration: &ConfigurationId) -> &'a PanelTrustStatus {
    host.panel_trust_status()
        .iter()
        .find(|status| status.configuration == *configuration)
        .unwrap()
}

#[test]
fn panel_trust_requires_consent_verified_health_and_contract_and_stores_nothing_otherwise() {
    use PanelCapability::{ClaudePermissionRequest, ClaudeWrite, Stop};
    use PanelSurface::{Cli, VsCodePanel};
    use TrustRejection::{CapabilityNotAllowed, HealthNotVerified, NotApproved};
    let (temp, path) = fixture();
    let panel = panel_configuration(temp.path(), "claude");
    let other = panel_configuration(temp.path(), "other");
    let id = identity(&panel);
    let mut host = bare_host(&path);
    let runtime = executor();
    runtime.block_on(async {
        let mut configured = verified(&panel);
        configured.status = ConnectionHealth::Configured;
        let mut unbound = verified(&panel);
        unbound.configuration = None;
        let cases: [(
            PanelSurface,
            &[PanelCapability],
            HealthReport,
            bool,
            TrustRejection,
        ); 8] = [
            (VsCodePanel, &[Stop], verified(&panel), false, NotApproved),
            (VsCodePanel, &[Stop], configured, true, HealthNotVerified),
            // A verified connection of another configuration is no evidence for this one.
            (
                VsCodePanel,
                &[Stop],
                verified(&other),
                true,
                HealthNotVerified,
            ),
            (VsCodePanel, &[Stop], unbound, true, HealthNotVerified),
            (
                VsCodePanel,
                &[],
                verified(&panel),
                true,
                CapabilityNotAllowed,
            ),
            // CLI surfaces allow nothing, whatever the provider's panel contract says.
            (
                Cli,
                &[Stop, ClaudeWrite],
                verified(&panel),
                true,
                CapabilityNotAllowed,
            ),
            (
                Cli,
                &[ClaudePermissionRequest],
                verified(&panel),
                true,
                CapabilityNotAllowed,
            ),
            (Cli, &[Stop], verified(&panel), true, CapabilityNotAllowed),
        ];
        for (surface, capabilities, health, consent, expected) in cases {
            assert_eq!(
                host.approve_panel_trust(
                    &panel,
                    surface,
                    capabilities,
                    health,
                    consent,
                    SystemTime::now()
                )
                .await,
                Err(RuntimeError::Trust(expected))
            );
        }
        let record = PanelTrustRecord {
            provider: Provider::Claude,
            configuration: id.clone(),
            scope: 1,
            surface: 1,
            capabilities: 1,
            contract_version: 1,
            approved_at: SystemTime::now(),
            directory: panel.directory.to_str().unwrap().to_owned(),
        };
        // Code outside this crate cannot build these; the guard still refuses them here.
        for change in [
            TrustChange::Approve(record),
            TrustChange::Revoke {
                provider: Provider::Claude,
                configuration: id.clone(),
            },
        ] {
            let action = MaintenanceAction::PanelTrust(PanelTrustChange(change));
            assert_eq!(
                host.maintenance(action).await,
                Err(RuntimeError::Storage(StorageError::ApprovalRequired))
            );
        }
        assert!(host.panel_trust_status().is_empty());
        assert_eq!(deliver(&host, &id, "untrusted").await, Ack::Queued);
        let data = committed(&host, &["untrusted"]).await;
        assert_ne!(session(&data, "untrusted").state, AgentState::ReadyToReview);
        assert!(data.notifications.records.is_empty());
    });
    host.shutdown().unwrap();
    assert!(
        Storage::open(&path)
            .unwrap()
            .panel_trust()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn approved_stop_is_reviewable_and_revoke_keeps_last_known_state_and_notifications() {
    let (temp, path) = fixture();
    let panel = panel_configuration(temp.path(), "claude");
    let id = identity(&panel);
    let mut host = bare_host(&path);
    let runtime = executor();
    runtime.block_on(async {
        assert_eq!(deliver(&host, &id, "before").await, Ack::Queued);
        approve_stop(&mut host, &panel).await;
        let approved = status(&host, &id);
        assert_eq!(approved.validity, PanelTrustValidity::Valid);
        assert_eq!(approved.surface, Some(PanelSurface::VsCodePanel));
        assert_eq!(approved.active, [PanelCapability::Stop]);
        assert!(host.capability_verified(Provider::Claude, &id, PanelCapability::Stop));
        assert!(!host.capability_verified(Provider::Claude, &id, PanelCapability::ClaudeWrite));
        assert_eq!(deliver(&host, &id, "after").await, Ack::Durable);
        let data = committed(&host, &["before", "after"]).await;
        assert_eq!(session(&data, "after").state, AgentState::ReadyToReview);
        assert_eq!(
            session(&data, "after").freshness,
            SessionFreshness::LiveVerified
        );
        assert_eq!(
            session(&data, "before").freshness,
            SessionFreshness::LastKnown
        );
        assert_eq!(data.notifications.records.len(), 1);
        assert!(host.next_live_notification().is_some());

        assert_eq!(
            host.revoke_panel_trust(Provider::Claude, &id).await,
            Ok(true)
        );
        assert!(host.panel_trust_status().is_empty());
        assert!(!host.capability_verified(Provider::Claude, &id, PanelCapability::Stop));
        let revoked = host.snapshot(None, None, None).await.unwrap();
        let kept = session(&revoked, "after");
        assert_eq!(kept.state, AgentState::ReadyToReview);
        assert_eq!(kept.freshness, SessionFreshness::LastKnown);
        assert_eq!(revoked.notifications.records.len(), 1);
        assert_eq!(revoked.notifications.records[0].read_at, None);
        assert_eq!(revoked.notifications.records[0].dismissed_at, None);

        assert_eq!(deliver(&host, &id, "after").await, Ack::Queued);
        let mut direct = event("direct", EventKind::Stop, None);
        direct.metadata.configuration = Some(id.clone());
        submit(&host, direct, SignalEvidence::LiveVerified)
            .result()
            .await
            .unwrap();
        let later = host.snapshot(None, None, None).await.unwrap();
        assert_ne!(session(&later, "direct").state, AgentState::ReadyToReview);
        assert!(
            later
                .sessions
                .records
                .iter()
                .all(|entry| entry.freshness == SessionFreshness::LastKnown)
        );
        assert_eq!(later.notifications.records.len(), 1);
        assert!(host.next_live_notification().is_none());
        assert_eq!(
            host.revoke_panel_trust(Provider::Claude, &id).await,
            Ok(false)
        );
    });
    host.shutdown().unwrap();
    drop(host);
    let restored = bare_host(&path);
    assert!(restored.panel_trust_status().is_empty());
    assert!(!restored.capability_verified(Provider::Claude, &id, PanelCapability::Stop));
}

/// A host with launch attestations, which unlike stored approvals may select Write today.
fn attested_host(
    path: &Path,
    configurations: &[&ConfigurationId],
    capabilities: &[PanelCapability],
) -> Box<RuntimeHost> {
    let trust = configurations
        .iter()
        .map(|configuration| attest(configuration, capabilities))
        .collect();
    let Launch::Host(host) = RuntimeHost::launch_portable(path, trust).unwrap() else {
        panic!("expected instance ownership");
    };
    host
}

fn attest(configuration: &ConfigurationId, capabilities: &[PanelCapability]) -> PanelTrust {
    PanelTrust::approve(
        Provider::Claude,
        configuration.clone(),
        capabilities.to_vec(),
        true,
    )
    .unwrap()
}

/// A Claude Write as the receiver normalizes it. Normal priority, so it waits in the queue.
fn write(id: &str, configuration: &ConfigurationId) -> NormalizedEvent {
    let mut write = event(
        id,
        EventKind::Activity(klauvie_domain::Activity {
            category: klauvie_domain::ActivityCategory::FileEdit,
            tool_name: Some("Write"),
        }),
        None,
    );
    write.metadata.configuration = Some(configuration.clone());
    write
}

#[test]
fn revoke_downgrades_events_already_queued() {
    use PanelCapability::{ClaudeWrite, Stop};
    let (temp, path) = fixture();
    let revoked = identity(&panel_configuration(temp.path(), "revoked"));
    let trusted = identity(&panel_configuration(temp.path(), "trusted"));
    let mut host = attested_host(&path, &[&revoked, &trusted], &[Stop, ClaudeWrite]);
    let runtime = executor();
    runtime.block_on(async {
        for (id, configuration) in [("queued-revoked", &revoked), ("queued-trusted", &trusted)] {
            // Normal events wait up to `NORMAL_FLUSH` in the queue before the writer takes them.
            assert!(matches!(
                submit(
                    &host,
                    write(id, configuration),
                    SignalEvidence::LiveVerified
                ),
                Submission::Queued
            ));
        }
        // A launch attestation has no stored record to remove.
        assert_eq!(
            host.revoke_panel_trust(Provider::Claude, &revoked).await,
            Ok(false)
        );
        let data = committed(&host, &["queued-revoked", "queued-trusted"]).await;
        assert_eq!(
            session(&data, "queued-revoked").freshness,
            SessionFreshness::LastKnown
        );
        assert_eq!(
            session(&data, "queued-trusted").freshness,
            SessionFreshness::LiveVerified
        );
    });
    host.shutdown().unwrap();
}

#[test]
fn narrowing_capabilities_downgrades_queued_events_of_the_removed_capability() {
    use PanelCapability::{ClaudeWrite, Stop};
    let (temp, path) = fixture();
    let narrowed = identity(&panel_configuration(temp.path(), "narrowed"));
    let kept = identity(&panel_configuration(temp.path(), "kept"));
    let mut host = attested_host(&path, &[&narrowed, &kept], &[Stop, ClaudeWrite]);
    let runtime = executor();
    runtime.block_on(async {
        assert_eq!(
            deliver(&host, &narrowed, "narrowed-stop").await,
            Ack::Durable
        );
        for (id, configuration) in [("narrowed-write", &narrowed), ("kept-write", &kept)] {
            assert!(matches!(
                submit(
                    &host,
                    write(id, configuration),
                    SignalEvidence::LiveVerified
                ),
                Submission::Queued
            ));
        }
        // Same keys, fewer capabilities: Write is withdrawn from one configuration only.
        receiver(&host).replace_panel_trust(vec![
            attest(&narrowed, &[Stop]),
            attest(&kept, &[Stop, ClaudeWrite]),
        ]);
        let data = committed(&host, &["narrowed-write", "kept-write"]).await;
        assert_eq!(
            session(&data, "narrowed-write").freshness,
            SessionFreshness::LastKnown
        );
        assert_eq!(
            session(&data, "kept-write").freshness,
            SessionFreshness::LiveVerified
        );
        // The capability that remains still verifies, and its session stays live.
        assert_eq!(
            session(&data, "narrowed-stop").freshness,
            SessionFreshness::LiveVerified
        );
        assert_eq!(
            deliver(&host, &narrowed, "narrowed-later").await,
            Ack::Durable
        );
        assert!(matches!(
            submit(
                &host,
                write("narrowed-write", &narrowed),
                SignalEvidence::LiveVerified
            ),
            Submission::Queued
        ));
    });
    host.shutdown().unwrap();
}

/// Run a real `HealthCheck` of `configuration` to its final report.
fn health_check(
    configuration: &Configuration,
    forwarder: &Path,
    evidence: Option<crate::ConnectionEvidence>,
) -> HealthReport {
    let mut check = crate::HealthCheck::start(
        configuration.clone(),
        forwarder.to_owned(),
        vec![],
        evidence,
        Duration::from_secs(2),
        || ReceiverHealth::Authenticated,
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let report = check.poll();
        if report.status != ConnectionHealth::Checking {
            return report;
        }
        assert!(Instant::now() < deadline, "health check did not finish");
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn untrusted_delivery_verifies_only_its_own_connection_and_grants_nothing() {
    let (temp, path) = fixture();
    let panel = panel_configuration(temp.path(), "claude");
    let other = panel_configuration(temp.path(), "other");
    let id = identity(&panel);
    let forwarder = temp.path().join("klauvie-hook.exe");
    fs::write(&forwarder, b"synthetic forwarder path").unwrap();
    for configuration in [&panel, &other] {
        crate::HookPlan::prepare(configuration, crate::Action::Install, &forwarder, &[])
            .unwrap()
            .apply(true)
            .unwrap();
    }
    let mut host = bare_host(&path);
    let runtime = executor();
    runtime.block_on(async {
        assert!(host.panel_delivery(&panel).is_none());
        assert_eq!(
            health_check(&panel, &forwarder, None).status,
            ConnectionHealth::Configured
        );

        // No trust yet: the Stop is only observed, yet the receiver keeps its delivery receipt.
        assert_eq!(deliver(&host, &id, "untrusted").await, Ack::Queued);
        let data = committed(&host, &["untrusted"]).await;
        let observed = session(&data, "untrusted");
        assert_ne!(observed.state, AgentState::ReadyToReview);
        assert_eq!(observed.freshness, SessionFreshness::LastKnown);
        assert!(data.notifications.records.is_empty());
        assert!(host.next_live_notification().is_none());
        assert!(host.panel_trust_status().is_empty());
        assert!(!host.capability_verified(Provider::Claude, &id, PanelCapability::Stop));
        assert!(host.panel_delivery(&other).is_none());

        let delivery = host.panel_delivery(&panel).unwrap();
        let evidence =
            crate::ConnectionEvidence::from_confirmed_panel_delivery(&panel, delivery).unwrap();
        let report = health_check(&panel, &forwarder, Some(evidence));
        assert_eq!(report.status, ConnectionHealth::Verified);
        assert!(report.verifies(&panel));
        assert!(!report.verifies(&other));
        // Verifying the connection changes nothing by itself.
        assert!(host.panel_trust_status().is_empty());
        assert_eq!(deliver(&host, &id, "still-untrusted").await, Ack::Queued);
        assert!(host.next_live_notification().is_none());

        // The receipt of one configuration cannot verify another one.
        let delivery = host.panel_delivery(&panel).unwrap();
        assert!(
            crate::ConnectionEvidence::from_confirmed_panel_delivery(&other, delivery).is_err()
        );

        host.approve_panel_trust(
            &panel,
            PanelSurface::VsCodePanel,
            &[PanelCapability::Stop],
            report,
            true,
            SystemTime::now(),
        )
        .await
        .unwrap();
        assert_eq!(deliver(&host, &id, "trusted").await, Ack::Durable);
        let data = committed(&host, &["trusted"]).await;
        assert_eq!(session(&data, "trusted").state, AgentState::ReadyToReview);
        assert_eq!(
            session(&data, "untrusted").freshness,
            SessionFreshness::LastKnown
        );
        assert_eq!(data.notifications.records.len(), 1);
    });
    host.shutdown().unwrap();
}

#[test]
fn approvals_survive_restart_and_moved_or_unknown_records_never_apply() {
    let (temp, path) = fixture();
    let kept = panel_configuration(temp.path(), "kept");
    let moved = panel_configuration(temp.path(), "moved");
    // Codex stays Stop-only: its Write selection is what a later contract has to withdraw.
    let narrowed = codex_configuration(temp.path(), "narrowed");
    let (kept_id, moved_id, narrowed_id) = (identity(&kept), identity(&moved), identity(&narrowed));
    let unknown_id = ConfigurationId::new(&"b".repeat(64)).unwrap();
    let mut host = bare_host(&path);
    let runtime = executor();
    runtime.block_on(async {
        approve_stop(&mut host, &kept).await;
        approve_stop(&mut host, &moved).await;
    });
    host.shutdown().unwrap();
    drop(host);
    fs::rename(temp.path().join("moved"), temp.path().join("elsewhere")).unwrap();
    // Written outside the API: a record that also selected Write under a later contract, and
    // one with a capability bit this version does not know.
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    let directory = narrowed.directory.to_str().unwrap();
    for (provider, id, capabilities) in
        [(2, narrowed_id.as_str(), 3), (1, unknown_id.as_str(), 256)]
    {
        raw.execute(
            "INSERT INTO panel_trust VALUES (?4, ?1, 1, 1, ?2, 2, 0, ?3)",
            rusqlite::params![id, capabilities, directory, provider],
        )
        .unwrap();
    }
    drop(raw);

    let mut restored = bare_host(&path);
    assert_eq!(restored.health().panel_trust_error, None);
    assert_eq!(restored.panel_trust_status().len(), 4);
    let valid = status(&restored, &kept_id);
    assert_eq!(valid.validity, PanelTrustValidity::Valid);
    assert_eq!(valid.active, [PanelCapability::Stop]);
    let stale = status(&restored, &moved_id);
    assert_eq!(stale.validity, PanelTrustValidity::NeedsReapproval);
    assert_eq!(stale.selected, [PanelCapability::Stop]);
    assert!(stale.active.is_empty());
    let narrow = status(&restored, &narrowed_id);
    assert_eq!(narrow.validity, PanelTrustValidity::Valid);
    assert_eq!(narrow.contract_version, 2);
    assert_eq!(narrow.active, [PanelCapability::Stop]);
    assert_eq!(narrow.withdrawn_by_contract, [PanelCapability::ClaudeWrite]);
    let unreadable = status(&restored, &unknown_id);
    assert_eq!(unreadable.validity, PanelTrustValidity::Unreadable);
    assert!(unreadable.active.is_empty());

    assert!(restored.capability_verified(Provider::Claude, &kept_id, PanelCapability::Stop));
    assert!(!restored.capability_verified(Provider::Claude, &moved_id, PanelCapability::Stop));
    assert!(restored.capability_verified(Provider::Codex, &narrowed_id, PanelCapability::Stop));
    assert!(!restored.capability_verified(
        Provider::Codex,
        &narrowed_id,
        PanelCapability::ClaudeWrite
    ));
    assert!(!restored.capability_verified(Provider::Claude, &unknown_id, PanelCapability::Stop));
    // New capability bits never widen a stored approval.
    for capability in [
        PanelCapability::CodexPermissionRequest,
        PanelCapability::CodexRequestUserInput,
    ] {
        assert!(!restored.capability_verified(Provider::Codex, &narrowed_id, capability));
        assert!(!restored.capability_verified(Provider::Codex, &kept_id, capability));
    }
    runtime.block_on(async {
        assert_eq!(deliver(&restored, &kept_id, "kept").await, Ack::Durable);
        assert_eq!(deliver(&restored, &moved_id, "moved").await, Ack::Queued);
        // The user removes an invalid record; nothing else does.
        assert_eq!(
            restored
                .revoke_panel_trust(Provider::Claude, &moved_id)
                .await,
            Ok(true)
        );
    });
    restored.shutdown().unwrap();
    assert_eq!(
        Storage::open(&path).unwrap().panel_trust().unwrap().len(),
        3
    );
}

#[test]
fn unreadable_approvals_start_without_trust_and_report_the_error() {
    let (temp, path) = fixture();
    drop(Storage::open(&path).unwrap());
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    let directory = temp.path().to_str().unwrap();
    // One more row than a store may hold makes the whole list unreadable.
    for index in 0..=64 {
        raw.execute(
            "INSERT INTO panel_trust VALUES (1, ?1, 1, 1, 1, 1, 0, ?2)",
            rusqlite::params![format!("{index:064x}"), directory],
        )
        .unwrap();
    }
    drop(raw);
    let mut host = bare_host(&path);
    assert_eq!(
        host.health().panel_trust_error,
        Some(StorageError::InvalidSchema)
    );
    assert_eq!(host.health().startup_error, None);
    assert!(host.panel_trust_status().is_empty());
    let id = ConfigurationId::new(&format!("{:064x}", 0)).unwrap();
    assert_eq!(
        executor().block_on(deliver(&host, &id, "unread")),
        Ack::Queued
    );
    host.shutdown().unwrap();
}

#[test]
fn asking_the_claude_account_survives_a_restart_and_only_its_own_call_changes_it() {
    let (_temp, path) = fixture();
    let executor = executor();
    let mut host = bare_host(&path);
    assert!(
        !host.reads_claude_limits(),
        "off until the user turns it on"
    );
    let sneaky = executor.block_on(host.maintenance(MaintenanceAction::SetClaudeLimits(true)));
    assert!(sneaky.is_err());
    assert!(!host.reads_claude_limits());
    executor.block_on(host.set_claude_limits(true)).unwrap();
    assert!(host.reads_claude_limits());
    host.shutdown().unwrap();
    drop(host);

    let mut host = bare_host(&path);
    assert!(host.reads_claude_limits());
    executor.block_on(host.set_claude_limits(false)).unwrap();
    host.shutdown().unwrap();
    drop(host);
    assert!(!bare_host(&path).reads_claude_limits());
}
