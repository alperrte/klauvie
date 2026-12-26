use std::{
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use klauvie_adapters::{configuration_from_argument, encode_observation, parse_hook};
use klauvie_core::{NotificationKind, NotificationPriority, RegistryLimits, SignalEvidence};
use klauvie_domain::{
    Activity, ActivityCategory, AgentId, AgentState, AttentionKind, BackgroundTask, EventIdentity,
    EventKind, NormalizedEvent, Provider, ProviderEventId, SessionId, SessionKey, SessionLifecycle,
    SessionTitle, TaskKind, TaskReport, TurnId, WorkspaceId,
};
use klauvie_integrations::{
    EventCoordinator, NORMAL_FLUSH, PanelCapability, PanelTrust, PersistentEventReceiver,
    PipelineError, PipelineStatus, ProviderReport, Submission,
};
use klauvie_ipc::{Ack, HEALTH_PROBE};
use klauvie_storage::{NotificationView, Storage, StorageError};
use tokio::runtime::Builder;

fn event(id: &str, kind: EventKind, sequence: Option<u64>) -> NormalizedEvent {
    NormalizedEvent {
        provider: Provider::Claude,
        session_id: Some(SessionId::new(id).unwrap()),
        metadata: klauvie_domain::SessionMetadata {
            configuration: None,
            workspace: Some(WorkspaceId::new("synthetic-shared-workspace").unwrap()),
        },
        kind,
        identity: EventIdentity::Missing,
        received_at: UNIX_EPOCH + Duration::from_secs(sequence.unwrap_or(0)),
        trusted_occurred_at: None,
        trusted_sequence: sequence,
        turn: None,
        agents: Default::default(),
        asks_in_text: false,
    }
}

fn fixture() -> (tempfile::TempDir, std::path::PathBuf, EventCoordinator) {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path().join("data");
    let pipeline = start(&directory);
    (temp, directory, pipeline)
}

fn start(path: &std::path::Path) -> EventCoordinator {
    EventCoordinator::start(Storage::open(path).unwrap(), RegistryLimits::default()).unwrap()
}

fn wait(submission: Submission) -> Result<Ack, PipelineError> {
    match submission {
        Submission::Queued => Ok(Ack::Queued),
        Submission::Pending(result) => result.blocking_recv().unwrap(),
    }
}

fn submit(pipeline: &EventCoordinator, input: NormalizedEvent) -> Result<Ack, PipelineError> {
    wait(pipeline.submit(input, SignalEvidence::LiveVerified)?)
}

#[test]
fn real_retention_keeps_watermark_and_receipt_order_for_remaining_session() {
    let (_temp, path, first) = fixture();
    let old = event("retained-session", EventKind::SessionEnd, Some(40));
    let key = old.session_key().unwrap();
    assert_eq!(submit(&first, old), Ok(Ack::Queued));
    let now = std::time::SystemTime::now();
    let mut latest_activity = event("retained-session", EventKind::UserInputRequested, None);
    latest_activity.received_at = now;
    assert_eq!(
        wait(
            first
                .submit(latest_activity, SignalEvidence::ObservedOnly)
                .unwrap()
        ),
        Ok(Ack::Queued)
    );
    let stopped = first.shutdown().unwrap();
    assert_eq!(stopped.last_committed_receipt, Some(2));

    let mut storage = Storage::open(&path).unwrap();
    assert_eq!(storage.retention_step(now, 64).unwrap().removed_events, [1]);
    assert_eq!(
        storage
            .last_known_session(&key)
            .unwrap()
            .unwrap()
            .session
            .lifecycle,
        SessionLifecycle::Ended
    );
    drop(storage);

    let restarted = start(&path);
    let mut stale = event("retained-session", EventKind::Stop, Some(39));
    stale.received_at = now + Duration::from_secs(1);
    assert_eq!(submit(&restarted, stale), Ok(Ack::Durable));
    assert_eq!(restarted.status().last_committed_receipt, Some(3));
    assert_eq!(
        restarted.session(&key).unwrap().lifecycle,
        SessionLifecycle::Ended
    );
    assert!(restarted.next_notification().is_none());
    restarted.shutdown().unwrap();
}

fn until(pipeline: &EventCoordinator, ready: impl Fn(&PipelineStatus) -> bool) -> PipelineStatus {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let status = pipeline.status();
        if ready(&status) {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "pipeline remained incomplete: {status:?}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn important_events_and_notices_share_a_commit_and_only_trusted_ids_deduplicate() {
    let (_temp, path, pipeline) = fixture();
    let mut permission = event("a", EventKind::Attention(AttentionKind::Permission), None);
    permission.identity =
        EventIdentity::TrustedProvider(ProviderEventId::new("trusted-id").unwrap());
    let key = permission.session_key().unwrap();
    let started = Instant::now();
    assert_eq!(submit(&pipeline, permission.clone()), Ok(Ack::Durable));
    eprintln!("P1 durable submit-to-response: {:?}", started.elapsed());

    assert_eq!(
        submit(&pipeline, permission.clone()),
        Ok(Ack::DurableDuplicate)
    );
    permission.identity = EventIdentity::Missing;
    assert_eq!(submit(&pipeline, permission.clone()), Ok(Ack::Durable));
    assert_eq!(submit(&pipeline, permission), Ok(Ack::Durable));
    assert_eq!(
        submit(&pipeline, event("a", EventKind::Stop, None)),
        Ok(Ack::Durable)
    );
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::NeedsAttention(AttentionKind::Permission)
    );

    let popped: Vec<_> = std::iter::from_fn(|| pipeline.next_notification()).collect();
    assert_eq!(
        popped
            .iter()
            .map(|notice| notice.kind.priority())
            .collect::<Vec<_>>(),
        [
            NotificationPriority::P1,
            NotificationPriority::P1,
            NotificationPriority::P1,
            NotificationPriority::P2
        ]
    );
    assert_eq!(pipeline.shutdown().unwrap().committed_batches, 5);

    let storage = Storage::open(path).unwrap();
    let events = storage.events_after(Some(&key), None, 20).unwrap();
    let notices = storage
        .notifications_after(NotificationView::Active, None, 20)
        .unwrap();
    assert_eq!(events.len(), 4);
    assert_eq!(notices.len(), 4);
    for ((event, notice), published) in events.iter().zip(&notices).zip(popped) {
        assert_eq!(event.receipt_order, notice.receipt_order);
        assert_eq!(event.receipt_order as u64, published.receipt_order);
    }
}

#[test]
fn restart_restores_provider_watermark_from_session_even_after_event_removal() {
    let (_temp, path, pipeline) = fixture();
    let attention = event(
        "same-workspace-a",
        EventKind::Attention(AttentionKind::Question),
        Some(40),
    );
    let key = attention.session_key().unwrap();
    assert_eq!(submit(&pipeline, attention), Ok(Ack::Durable));
    let first = pipeline.next_notification().unwrap().receipt_order;
    pipeline.shutdown().unwrap();

    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    raw.pragma_update(None, "foreign_keys", true).unwrap();
    raw.execute(
        "DELETE FROM session_events WHERE receipt_order = ?1",
        [first as i64],
    )
    .unwrap();
    drop(raw);
    let pipeline = start(&path);

    assert_eq!(
        submit(
            &pipeline,
            event("same-workspace-a", EventKind::SessionEnd, Some(39))
        ),
        Ok(Ack::Queued)
    );
    assert_eq!(
        submit(
            &pipeline,
            event("same-workspace-a", EventKind::Stop, Some(38))
        ),
        Ok(Ack::Durable)
    );
    assert_eq!(
        submit(&pipeline, event("same-workspace-a", EventKind::Stop, None)),
        Ok(Ack::Durable)
    );
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::NeedsAttention(AttentionKind::Question)
    );
    assert!(pipeline.next_notification().is_none());

    // A different session cannot borrow the watermark, even in the same workspace.
    let other = event("same-workspace-b", EventKind::Stop, Some(1));
    let other_key = other.session_key().unwrap();
    assert_eq!(submit(&pipeline, other), Ok(Ack::Durable));
    assert_eq!(
        pipeline.session(&other_key).unwrap().state,
        AgentState::ReadyToReview
    );
    assert_eq!(pipeline.next_notification().unwrap().session, other_key);

    for (kind, sequence) in [(EventKind::SessionEnd, 41), (EventKind::Stop, 42)] {
        submit(&pipeline, event("same-workspace-a", kind, Some(sequence))).unwrap();
    }
    assert_eq!(
        pipeline.session(&key).unwrap().lifecycle,
        SessionLifecycle::Ended
    );
    assert!(pipeline.next_notification().is_none());
    submit(
        &pipeline,
        event("same-workspace-a", EventKind::SessionResume, Some(43)),
    )
    .unwrap();
    assert_eq!(
        submit(
            &pipeline,
            event("same-workspace-a", EventKind::Stop, Some(44))
        ),
        Ok(Ack::Durable)
    );
    assert_eq!(
        pipeline.next_notification().unwrap().kind,
        NotificationKind::ReadyToReview
    );
    let live = pipeline.session(&key).unwrap();
    assert_eq!(live.lifecycle, SessionLifecycle::Observed);
    pipeline.shutdown().unwrap();

    let storage = Storage::open(path).unwrap();
    let history = storage.events_after(Some(&key), None, 20).unwrap();
    assert_eq!(
        history
            .iter()
            .map(|item| item.trusted_sequence)
            .collect::<Vec<_>>(),
        [
            Some(39),
            Some(38),
            None,
            Some(41),
            Some(42),
            Some(43),
            Some(44)
        ]
    );
    assert!(history[0].receipt_order as u64 > first);
    assert_eq!(
        storage.last_known_session(&key).unwrap().unwrap().session,
        live
    );
}

#[test]
fn failed_commit_has_no_durable_ack_cache_or_notification_and_busy_is_bounded() {
    let (_temp, path, pipeline) = fixture();
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    raw.execute_batch(
        "CREATE TRIGGER synthetic_fail_at_commit AFTER INSERT ON notifications BEGIN
          INSERT INTO session_events(provider, provider_session_id, kind, evidence, received_utc)
              VALUES (1, 'synthetic-missing-foreign-key', 0, 0, 0);
         END;",
    )
    .unwrap();
    let stop = event("a", EventKind::Stop, None);
    let key = stop.session_key().unwrap();
    let error = submit(&pipeline, stop.clone()).unwrap_err();
    assert_eq!(error.ack(), Ack::Busy);
    assert_eq!(pipeline.status().last_error, Some(error));
    assert_eq!(pipeline.status().last_committed_receipt, None);
    assert!(pipeline.session(&key).is_none());
    assert!(pipeline.next_notification().is_none());
    for table in ["sessions", "session_events", "notifications"] {
        let count = raw
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }
    raw.execute_batch("DROP TRIGGER synthetic_fail_at_commit; BEGIN IMMEDIATE;")
        .unwrap();
    let started = Instant::now();
    assert_eq!(
        submit(&pipeline, stop.clone()),
        Err(PipelineError::Storage(StorageError::Busy))
    );
    eprintln!("SQLite writer lock reply: {:?}", started.elapsed());
    assert!(pipeline.next_notification().is_none());
    raw.execute_batch("ROLLBACK;").unwrap();

    assert_eq!(submit(&pipeline, stop), Ok(Ack::Durable));
    assert!(pipeline.next_notification().is_some());
    pipeline.shutdown().unwrap();
    assert!(
        Storage::open(path)
            .unwrap()
            .last_known_session(&key)
            .unwrap()
            .is_some()
    );
}

#[test]
fn normal_events_wait_for_a_batch_and_dropped_ack_wait_does_not_cancel_commit() {
    let (_temp, path, pipeline) = fixture();
    let started = Instant::now();
    for _ in 0..4 {
        assert_eq!(
            submit(&pipeline, event("p3", EventKind::UserInputRequested, None)),
            Ok(Ack::Queued)
        );
    }
    assert_eq!(pipeline.status().committed_batches, 0);
    let status = until(&pipeline, |status| status.last_committed_receipt == Some(4));
    eprintln!(
        "P3 four-event batch submit-to-commit: {:?}",
        started.elapsed()
    );
    assert!(started.elapsed() >= NORMAL_FLUSH);
    assert_eq!(status.committed_batches, 1);
    assert!(pipeline.next_notification().is_none());

    let mut stop = event("p2", EventKind::Stop, None);
    stop.identity =
        EventIdentity::TrustedProvider(ProviderEventId::new("lost-ack-fixture").unwrap());
    let key = stop.session_key().unwrap();
    let pending = pipeline
        .submit(stop.clone(), SignalEvidence::LiveVerified)
        .unwrap();
    assert!(matches!(pending, Submission::Pending(_)));
    drop(pending);
    until(&pipeline, |status| status.last_committed_receipt == Some(5));
    assert_eq!(submit(&pipeline, stop), Ok(Ack::DurableDuplicate));
    assert_eq!(pipeline.next_notification().unwrap().session, key);
    assert!(pipeline.next_notification().is_none());
    pipeline.shutdown().unwrap();

    let storage = Storage::open(path).unwrap();
    assert_eq!(storage.events_after(None, None, 20).unwrap().len(), 5);
    assert!(storage.notification(5).unwrap().is_some());
}

#[test]
fn persistent_receiver_keeps_panel_trust_and_does_not_create_probe_records() {
    let (_temp, path, pipeline) = fixture();
    let id = configuration_from_argument(&"a".repeat(64)).unwrap();
    let trust = PanelTrust::approve(
        Provider::Claude,
        id.clone(),
        vec![
            PanelCapability::Stop,
            PanelCapability::ClaudePermissionRequest,
        ],
        true,
    )
    .unwrap();
    let receiver = PersistentEventReceiver::new(pipeline, vec![trust]);
    let runtime = Builder::new_current_thread().build().unwrap();
    runtime.block_on(async {
        assert_eq!(
            receiver
                .accept_authenticated(HEALTH_PROBE, UNIX_EPOCH)
                .await
                .unwrap()
                .0,
            Ack::Healthy
        );
        assert_eq!(
            receiver
                .accept_authenticated(b"{ malformed", UNIX_EPOCH)
                .await
                .unwrap()
                .0,
            Ack::Rejected
        );
        for (provider, event_name, config, ack) in [
            (Provider::Codex, "Stop", Some(id.clone()), Ack::Queued),
            (Provider::Claude, "Stop", None, Ack::Queued),
            (
                Provider::Claude,
                "PermissionRequest",
                Some(id.clone()),
                Ack::Durable,
            ),
            (Provider::Claude, "Stop", Some(id.clone()), Ack::Durable),
        ] {
            let raw = format!(r#"{{"hook_event_name":"{event_name}","session_id":"fixture"}}"#);
            let mut body = parse_hook(provider, raw.as_bytes()).unwrap();
            let bound = config.is_some();
            body.configuration = config;
            let result = receiver
                .accept_authenticated(&encode_observation(&body).unwrap(), UNIX_EPOCH)
                .await
                .unwrap();
            assert_eq!(result.0, ack);
            // A receipt proves the connection of its configuration, trusted or not.
            assert_eq!(result.1.is_some(), bound && event_name == "Stop");
        }
    });
    assert_eq!(
        receiver
            .coordinator()
            .next_notification()
            .unwrap()
            .kind
            .priority(),
        NotificationPriority::P1
    );
    assert_eq!(
        receiver
            .coordinator()
            .next_notification()
            .unwrap()
            .kind
            .priority(),
        NotificationPriority::P2
    );
    assert!(receiver.coordinator().next_notification().is_none());
    receiver.into_coordinator().shutdown().unwrap();
    let disk = Storage::open(path).unwrap();
    assert_eq!(disk.events_after(None, None, 20).unwrap().len(), 4);
    assert!(
        disk.last_known_session(&SessionKey {
            provider: Provider::Codex,
            session_id: SessionId::new("fixture").unwrap(),
        })
        .unwrap()
        .is_some()
    );
}

/// Hook payload to stored notification: the question and a bounded permission summary are kept,
/// while the raw command, its secret and untrusted content never reach the database.
#[test]
fn persistent_receiver_stores_bounded_content_with_its_notification_only() {
    use klauvie_domain::AttentionContent;
    use klauvie_domain::content::PermissionOperation;

    let (_temp, path, pipeline) = fixture();
    let id = configuration_from_argument(&"c".repeat(64)).unwrap();
    let trust = PanelTrust::approve(
        Provider::Claude,
        id.clone(),
        vec![
            PanelCapability::Stop,
            PanelCapability::ClaudePermissionRequest,
            PanelCapability::ClaudeAskUserQuestion,
        ],
        true,
    )
    .unwrap();
    let receiver = PersistentEventReceiver::new(pipeline, vec![trust]);
    let question = r#"{"hook_event_name":"PreToolUse","session_id":"asks","tool_name":"AskUserQuestion",
        "tool_input":{"questions":[{"question":"Which storage should the cache use?","header":"Storage",
        "multiSelect":false,"options":[{"label":"SQLite","description":"One local file"},{"label":"Memory"}]}]}}"#;
    let permission = r#"{"hook_event_name":"PermissionRequest","session_id":"runs","tool_name":"Bash",
        "tool_input":{"command":"curl -H 'Authorization: Bearer SYNTHETIC_SECRET_MARKER' https://example.invalid",
        "description":"Fetch the release notes"}}"#;
    // Not covered by the approval: observed only, so no notification and no content.
    let untrusted = r#"{"hook_event_name":"PreToolUse","session_id":"other","tool_name":"AskUserQuestion",
        "tool_input":{"questions":[{"question":"SYNTHETIC_UNTRUSTED_MARKER?","options":[]}]}}"#;
    let runtime = Builder::new_current_thread().build().unwrap();
    runtime.block_on(async {
        for (raw, config, ack) in [
            (question, Some(id.clone()), Ack::Durable),
            (permission, Some(id.clone()), Ack::Durable),
            (untrusted, None, Ack::Queued),
        ] {
            let mut body = parse_hook(Provider::Claude, raw.as_bytes()).unwrap();
            body.configuration = config;
            let result = receiver
                .accept_authenticated(&encode_observation(&body).unwrap(), UNIX_EPOCH)
                .await
                .unwrap();
            assert_eq!(result.0, ack);
        }
    });
    receiver.into_coordinator().shutdown().unwrap();

    let disk = Storage::open(&path).unwrap();
    let stored = disk
        .notifications_after(NotificationView::History, None, 20)
        .unwrap();
    assert_eq!(stored.len(), 2);
    let Some(AttentionContent::Questions(set)) = &stored[0].content else {
        panic!("question content missing: {:?}", stored[0].content);
    };
    let asked = &set.questions()[0];
    assert_eq!(asked.text().as_str(), "Which storage should the cache use?");
    assert_eq!(asked.header().unwrap().as_str(), "Storage");
    assert_eq!(asked.multi_select(), Some(false));
    let labels: Vec<_> = asked.options().iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["SQLite", "Memory"]);
    assert!(!set.truncated());
    let Some(AttentionContent::Permission(summary)) = &stored[1].content else {
        panic!("permission content missing: {:?}", stored[1].content);
    };
    assert_eq!(summary.tool.as_str(), "Bash");
    assert_eq!(summary.operation, PermissionOperation::Command);
    assert_eq!(summary.program.as_ref().unwrap().as_str(), "curl");
    assert_eq!(
        summary.detail.as_ref().unwrap().as_str(),
        "Fetch the release notes"
    );
    drop(disk);

    for entry in std::fs::read_dir(&path).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for secret in [
            "SYNTHETIC_SECRET_MARKER",
            "SYNTHETIC_UNTRUSTED_MARKER",
            "Authorization",
            "example.invalid",
        ] {
            assert!(!text.contains(secret), "{secret} reached the database");
        }
    }
}

/// Codex' VS Code panel question (`request_user_input_async`, `title` and string options) reaches
/// the database and the read side with its text and options, like Claude's.
#[test]
fn persistent_receiver_stores_codex_async_question_content() {
    use klauvie_domain::AttentionContent;

    let (_temp, path, pipeline) = fixture();
    let id = configuration_from_argument(&"d".repeat(64)).unwrap();
    let trust = PanelTrust::approve(
        Provider::Codex,
        id.clone(),
        vec![
            PanelCapability::Stop,
            PanelCapability::CodexRequestUserInput,
        ],
        true,
    )
    .unwrap();
    let receiver = PersistentEventReceiver::new(pipeline, vec![trust]);
    let raw = r#"{"hook_event_name":"PreToolUse","session_id":"codex-asks","turn_id":"t1",
        "tool_name":"request_user_input_async",
        "tool_input":{"questions":[{"title":"Which database should we use?","options":["Postgres","SQLite"]}]}}"#;
    let runtime = Builder::new_current_thread().build().unwrap();
    runtime.block_on(async {
        let mut body = parse_hook(Provider::Codex, raw.as_bytes()).unwrap();
        body.configuration = Some(id.clone());
        let result = receiver
            .accept_authenticated(&encode_observation(&body).unwrap(), UNIX_EPOCH)
            .await
            .unwrap();
        assert_eq!(result.0, Ack::Durable);
    });
    receiver.into_coordinator().shutdown().unwrap();

    let disk = Storage::open(&path).unwrap();
    let stored = disk
        .notifications_after(NotificationView::History, None, 20)
        .unwrap();
    assert_eq!(stored.len(), 1);
    let Some(AttentionContent::Questions(set)) = &stored[0].content else {
        panic!("question content missing: {:?}", stored[0].content);
    };
    let asked = &set.questions()[0];
    assert_eq!(asked.text().as_str(), "Which database should we use?");
    assert_eq!(asked.header(), None);
    assert_eq!(asked.multi_select(), None);
    let labels: Vec<_> = asked.options().iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["Postgres", "SQLite"]);
    assert!(asked.options().iter().all(|o| o.description.is_none()));
}

#[test]
fn startup_maintenance_and_ingestion_share_the_writer_without_discarding_important_events() {
    use klauvie_integrations::{MaintenanceAction, MaintenanceResult};
    use std::time::SystemTime;

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("data");
    let mut storage = Storage::open(&path).unwrap();
    let now = SystemTime::now();
    let mut expired = event("anonymous", EventKind::Unknown, None);
    expired.session_id = None;
    expired.received_at = now - Duration::from_secs(15 * 86_400);
    storage
        .transaction(|tx| {
            for _ in 0..130 {
                tx.insert_event(&expired, SignalEvidence::ObservedOnly)?;
            }
            Ok(())
        })
        .unwrap();
    let pipeline =
        EventCoordinator::start_with_lifecycle(storage, RegistryLimits::default()).unwrap();
    let mut important = event(
        "during-cleanup",
        EventKind::Attention(AttentionKind::Question),
        None,
    );
    let key = important.session_key().unwrap();
    important.received_at = now;
    let start = Instant::now();
    assert_eq!(submit(&pipeline, important), Ok(Ack::Durable));
    eprintln!(
        "P1 submit-to-commit while startup cleanup was scheduled: {:?}",
        start.elapsed()
    );
    let notice = pipeline.next_notification().unwrap();
    assert_eq!(notice.session, key);
    let status = until(&pipeline, |status| status.maintenance_cycles >= 1);
    assert!(status.last_maintenance_error.is_none());
    let measurements = pipeline
        .request_maintenance(MaintenanceAction::Measure)
        .unwrap()
        .blocking_recv()
        .unwrap()
        .unwrap();
    assert!(matches!(measurements, MaintenanceResult::Size(size) if size.database_bytes > 0));
    pipeline.shutdown().unwrap();

    let storage = Storage::open(path).unwrap();
    let remaining = storage.events_after(None, None, 20).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].receipt_order as u64, notice.receipt_order);
    assert!(
        storage
            .notification(remaining[0].receipt_order)
            .unwrap()
            .is_some()
    );
    assert_eq!(storage.routine_backups().unwrap().len(), 1);
}

const WORKING: EventKind = EventKind::Activity(Activity {
    category: ActivityCategory::CommandExecution,
    tool_name: None,
});
const QUESTION: EventKind = EventKind::Attention(AttentionKind::Question);

/// A real hook event: no trusted sequence, so only the turn rule can resolve an attention.
fn turned(kind: EventKind, tick: u64, turn: Option<&str>) -> NormalizedEvent {
    let mut value = event("turn-session", kind, None);
    value.received_at = UNIX_EPOCH + Duration::from_secs(tick);
    value.turn = turn.map(|turn| TurnId::new(turn).unwrap());
    value
}

fn stored_turns(path: &std::path::Path) -> Vec<String> {
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    let mut statement = raw
        .prepare("SELECT turn FROM session_attention_turns")
        .unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn durable_stop_of_the_attention_turn_resolves_it_and_keeps_the_finished_turn() {
    let (_temp, path, pipeline) = fixture();
    let key = turned(QUESTION, 1, None).session_key().unwrap();
    for (kind, sequence) in [(QUESTION, 1), (WORKING, 2)] {
        submit(&pipeline, turned(kind, sequence, Some("turn-a"))).unwrap();
    }
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::NeedsAttention(AttentionKind::Question)
    );
    assert_eq!(
        submit(&pipeline, turned(EventKind::Stop, 3, Some("turn-a"))),
        Ok(Ack::Durable)
    );
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ReadyToReview
    );
    pipeline.shutdown().unwrap();
    // The finished turn stays known, so a repeated Stop of it announces nothing.
    assert_eq!(stored_turns(&path), ["turn-a"]);
}

#[test]
fn durable_stop_with_a_different_or_missing_turn_never_resolves_attention() {
    let (_temp, path, pipeline) = fixture();
    let key = turned(QUESTION, 1, None).session_key().unwrap();
    submit(&pipeline, turned(QUESTION, 1, Some("turn-a"))).unwrap();
    for (sequence, turn) in [(2, Some("turn-b")), (3, None)] {
        submit(&pipeline, turned(EventKind::Stop, sequence, turn)).unwrap();
        assert_eq!(
            pipeline.session(&key).unwrap().state,
            AgentState::NeedsAttention(AttentionKind::Question)
        );
    }
    pipeline.shutdown().unwrap();
    assert_eq!(stored_turns(&path), ["turn-a"]);

    // An attention event without a turn has no turn to match, so no Stop can close it.
    let (_temp, path, pipeline) = fixture();
    submit(&pipeline, turned(QUESTION, 1, None)).unwrap();
    submit(&pipeline, turned(EventKind::Stop, 2, Some("turn-a"))).unwrap();
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::NeedsAttention(AttentionKind::Question)
    );
    pipeline.shutdown().unwrap();
    assert!(stored_turns(&path).is_empty());
}

#[test]
fn durable_attention_stays_locked_for_another_turn_until_its_own_stop() {
    let (_temp, _path, pipeline) = fixture();
    let key = turned(QUESTION, 1, None).session_key().unwrap();
    submit(&pipeline, turned(QUESTION, 1, Some("turn-a"))).unwrap();
    submit(&pipeline, turned(EventKind::Stop, 2, Some("turn-b"))).unwrap();
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::NeedsAttention(AttentionKind::Question)
    );
    submit(&pipeline, turned(EventKind::Stop, 3, Some("turn-a"))).unwrap();
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ReadyToReview
    );
}

#[test]
fn a_newer_turn_closes_an_interrupted_dialog_after_a_restart() {
    let (_temp, path, pipeline) = fixture();
    let key = turned(QUESTION, 1, None).session_key().unwrap();
    submit(&pipeline, turned(QUESTION, 1, Some("turn-a"))).unwrap();
    pipeline.shutdown().unwrap();

    // The user interrupted turn a. Turn b asks again, and its turn is stored in place of a's.
    let pipeline = start(&path);
    submit(&pipeline, turned(QUESTION, 2, Some("turn-b"))).unwrap();
    pipeline.shutdown().unwrap();
    assert_eq!(stored_turns(&path), ["turn-b"]);

    // Turn b is interrupted too. Turn c ends with nothing in flight, so no dialog is open.
    let pipeline = start(&path);
    let mut stop = turned(EventKind::Stop, 3, Some("turn-c"));
    stop.agents.background = Some(Vec::new());
    submit(&pipeline, stop).unwrap();
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ReadyToReview
    );
    pipeline.shutdown().unwrap();
    assert_eq!(stored_turns(&path), ["turn-c"], "the finished turn");
}

#[test]
fn attention_turn_survives_a_restart_and_its_stop_still_resolves_it() {
    let (_temp, path, pipeline) = fixture();
    let key = turned(QUESTION, 1, None).session_key().unwrap();
    submit(&pipeline, turned(QUESTION, 1, Some("turn-a"))).unwrap();
    pipeline.shutdown().unwrap();
    assert_eq!(stored_turns(&path), ["turn-a"]);

    let pipeline = start(&path);
    submit(&pipeline, turned(EventKind::Stop, 2, Some("turn-b"))).unwrap();
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::NeedsAttention(AttentionKind::Question)
    );
    submit(&pipeline, turned(EventKind::Stop, 3, Some("turn-a"))).unwrap();
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ReadyToReview
    );
    pipeline.shutdown().unwrap();
    assert_eq!(stored_turns(&path), ["turn-a"], "the finished turn");
}

#[test]
fn an_answered_question_stops_waiting_and_stays_so_after_a_restart() {
    let (_temp, path, pipeline) = fixture();
    let key = turned(QUESTION, 1, None).session_key().unwrap();
    submit(&pipeline, turned(QUESTION, 1, Some("turn-a"))).unwrap();
    pipeline.shutdown().unwrap();

    // Klauvie restarted while the question was open. The answer is stored without a delay.
    let pipeline = start(&path);
    assert_eq!(
        submit(
            &pipeline,
            turned(EventKind::QuestionAnswered, 2, Some("turn-a"))
        ),
        Ok(Ack::Durable)
    );
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ActivityObserved
    );
    assert!(pipeline.next_notification().is_none());
    pipeline.shutdown().unwrap();
    assert!(stored_turns(&path).is_empty());
    let storage = Storage::open(&path).unwrap();
    assert_eq!(notices(&storage), 1);
    // The log keeps the answer as the tool activity it is.
    assert_eq!(
        storage.events_after(None, None, 20).unwrap()[1].kind,
        EventKind::Activity(Activity {
            category: ActivityCategory::ToolActivity,
            tool_name: None,
        })
    );
}

#[test]
fn an_answer_keeps_the_session_waiting_for_a_second_request_after_a_restart_too() {
    let permission = EventKind::Attention(AttentionKind::Permission);
    let (_temp, path, pipeline) = fixture();
    let key = turned(QUESTION, 1, None).session_key().unwrap();
    let waits = |pipeline: &EventCoordinator| {
        submit(
            pipeline,
            turned(EventKind::QuestionAnswered, 3, Some("turn-a")),
        )
        .unwrap();
        pipeline.session(&key).unwrap().state == AgentState::NeedsAttention(AttentionKind::Question)
    };
    submit(&pipeline, turned(QUESTION, 1, Some("turn-a"))).unwrap();
    submit(&pipeline, turned(permission, 2, Some("turn-a"))).unwrap();
    assert!(waits(&pipeline));
    pipeline.shutdown().unwrap();
    let pipeline = start(&path);
    assert!(waits(&pipeline));
    // The end of the turn still closes both, and the next question waits alone again.
    submit(&pipeline, turned(EventKind::Stop, 4, Some("turn-a"))).unwrap();
    submit(&pipeline, turned(QUESTION, 5, Some("turn-b"))).unwrap();
    submit(
        &pipeline,
        turned(EventKind::QuestionAnswered, 6, Some("turn-b")),
    )
    .unwrap();
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ActivityObserved
    );
}

/// A stopped turn that asked something stays stopped after a restart, and its own late `Stop` is
/// still no finish. The question stays in the notification history.
#[test]
fn a_stopped_turn_survives_a_restart_and_keeps_its_notification() {
    let (_temp, path, pipeline) = fixture();
    let key = turned(QUESTION, 1, None).session_key().unwrap();
    submit(&pipeline, turned(QUESTION, 1, Some("turn-a"))).unwrap();
    // Queued, not durable: the shutdown commits it.
    submit(&pipeline, turned(EventKind::Interrupted, 2, None)).unwrap();
    pipeline.shutdown().unwrap();

    let storage = Storage::open(&path).unwrap();
    let saved = storage.last_known_session(&key).unwrap().unwrap().session;
    assert_eq!(saved.state, AgentState::Stopped);
    assert_eq!(notices(&storage), 1);
    drop(storage);

    let pipeline = start(&path);
    submit(&pipeline, turned(EventKind::Stop, 3, Some("turn-a"))).unwrap();
    assert_eq!(pipeline.session(&key).unwrap().state, AgentState::Stopped);
    submit(&pipeline, turned(EventKind::Stop, 4, Some("turn-b"))).unwrap();
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ReadyToReview
    );
    pipeline.shutdown().unwrap();
    assert_eq!(notices(&Storage::open(&path).unwrap()), 2);
}

fn notices(storage: &Storage) -> usize {
    storage
        .notifications_after(NotificationView::History, None, 10)
        .unwrap()
        .len()
}

fn subagent(id: &str) -> klauvie_domain::RunningAgent {
    klauvie_domain::RunningAgent {
        id: klauvie_domain::AgentId::new(id).unwrap(),
        kind: klauvie_domain::AgentKind::Subagent,
        name: klauvie_domain::AgentName::new("Explore"),
    }
}

/// Hook events carry no provider order. A session that ends with an agent open must not show it
/// as running after the next start either.
#[test]
fn an_unsequenced_session_end_closes_open_agents_for_the_next_start_too() {
    let (_temp, path, pipeline) = fixture();
    let mut parked = event("synthetic-ending", EventKind::Stop, None);
    let key = parked.session_key().unwrap();
    parked.agents.background = Some(vec![subagent("agent-1")]);
    submit(&pipeline, parked).unwrap();
    submit(
        &pipeline,
        event("synthetic-ending", EventKind::SessionEnd, None),
    )
    .unwrap();
    pipeline.shutdown().unwrap();

    let storage = Storage::open(&path).unwrap();
    let saved = storage.last_known_session(&key).unwrap().unwrap().session;
    assert!(saved.agents.is_empty());
    assert_eq!(saved.state, AgentState::Unknown);
    drop(storage);

    // The same session goes on after a resume.
    let pipeline = start(&path);
    let mut resumed = event("synthetic-ending", EventKind::Stop, None);
    resumed.agents.background = Some(vec![subagent("agent-2")]);
    submit(&pipeline, resumed).unwrap();
    let busy = pipeline.session(&key).unwrap();
    assert_eq!(busy.state, AgentState::ActivityObserved);
    assert_eq!(busy.agents, [subagent("agent-2")]);
}

/// Claude's editor extension opens and closes a session of its own with every window, without a
/// single prompt. Its end is the only event Klauvie gets, and an end alone is not a session. The
/// same holds for a session the user deleted from the history and closes afterwards.
#[test]
fn the_end_of_an_unknown_session_stores_nothing() {
    let (_temp, path, pipeline) = fixture();
    let ghost = event("synthetic-never-used", EventKind::SessionEnd, None);
    let key = ghost.session_key().unwrap();
    submit(&pipeline, ghost).unwrap();
    let used = event("synthetic-used", EventKind::Stop, None);
    let used_key = used.session_key().unwrap();
    submit(&pipeline, used).unwrap();
    submit(
        &pipeline,
        event("synthetic-used", EventKind::SessionEnd, None),
    )
    .unwrap();
    assert!(pipeline.session(&key).is_none());
    let status = pipeline.shutdown().unwrap();
    assert_eq!(status.last_error, None);

    let storage = Storage::open(&path).unwrap();
    assert!(storage.last_known_session(&key).unwrap().is_none());
    assert!(storage.last_known_session(&used_key).unwrap().is_some());
    drop(storage);
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    let events: i64 = raw
        .query_row("SELECT count(*) FROM session_events", [], |row| row.get(0))
        .unwrap();
    assert_eq!(events, 2, "only the used session's events are kept");
}

#[test]
fn a_stop_with_subagents_in_flight_is_silent_until_the_real_finish() {
    let (_temp, path, pipeline) = fixture();
    let key = turned(EventKind::Stop, 1, None).session_key().unwrap();
    submit(&pipeline, turned(WORKING, 1, None)).unwrap();

    // The main turn parks while a subagent still runs: no notice, so no popup, sound or R01.
    let mut parked = turned(EventKind::Stop, 2, None);
    parked.agents.background = Some(vec![subagent("agent-1")]);
    assert_eq!(submit(&pipeline, parked), Ok(Ack::Durable));
    let busy = pipeline.session(&key).unwrap();
    assert_eq!(busy.state, AgentState::ActivityObserved);
    assert_eq!(busy.agents, [subagent("agent-1")]);
    assert!(pipeline.next_notification().is_none());

    // The subagent's own stop is never a finish either.
    let mut inner = turned(EventKind::Stop, 3, None);
    inner.agents.within = Some(subagent("agent-1"));
    submit(&pipeline, inner).unwrap();
    assert!(pipeline.next_notification().is_none());
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ActivityObserved
    );

    // The agents survive a restart.
    pipeline.shutdown().unwrap();
    let pipeline = start(&path);
    let mut parked_again = turned(EventKind::Stop, 4, None);
    parked_again.agents.background = Some(vec![subagent("agent-2")]);
    submit(&pipeline, parked_again).unwrap();
    pipeline.shutdown().unwrap();
    let storage = Storage::open(&path).unwrap();
    let saved = storage.last_known_session(&key).unwrap().unwrap().session;
    assert_eq!(saved.agents, [subagent("agent-2")]);
    assert!(
        storage
            .notifications_after(NotificationView::Active, None, 20)
            .unwrap()
            .is_empty()
    );
    drop(storage);

    // The main Stop that reports nothing in flight is the one verified finish.
    let pipeline = start(&path);
    let mut finished = turned(EventKind::Stop, 5, None);
    finished.agents.background = Some(Vec::new());
    submit(&pipeline, finished).unwrap();
    let notice = pipeline.next_notification().unwrap();
    assert_eq!(notice.kind, NotificationKind::ReadyToReview);
    assert!(pipeline.session(&key).unwrap().agents.is_empty());
}

/// A background command holds the finish back, also when Klauvie restarts meanwhile. Its age and
/// the finished turn are stored, so neither a server nor a repeated Stop is judged anew.
#[test]
fn background_commands_and_the_finished_turn_survive_a_restart() {
    const SERVER_AGE: u64 = 16 * 60;
    let stop = |tick, turn, tasks: &[&str]| {
        let mut value = turned(EventKind::Stop, tick, Some(turn));
        value.agents.background = Some(Vec::new());
        value.agents.tasks = TaskReport::InFlight(
            tasks
                .iter()
                .map(|id| BackgroundTask {
                    id: AgentId::new(id).unwrap(),
                    kind: TaskKind::Shell,
                })
                .collect(),
        );
        value
    };
    let (_temp, path, pipeline) = fixture();
    let key = turned(WORKING, 1, None).session_key().unwrap();
    submit(&pipeline, stop(1, "turn-a", &["command"])).unwrap();
    assert!(pipeline.next_notification().is_none());
    assert_eq!(
        pipeline.session(&key).unwrap().state,
        AgentState::ActivityObserved
    );
    pipeline.shutdown().unwrap();

    let pipeline = start(&path);
    submit(&pipeline, stop(60, "turn-b", &["command"])).unwrap();
    assert!(pipeline.next_notification().is_none());
    pipeline.shutdown().unwrap();

    let pipeline = start(&path);
    submit(&pipeline, stop(SERVER_AGE, "turn-c", &["command"])).unwrap();
    assert_eq!(
        pipeline.next_notification().unwrap().kind,
        NotificationKind::ReadyToReview
    );
    pipeline.shutdown().unwrap();

    let pipeline = start(&path);
    submit(&pipeline, stop(SERVER_AGE + 1, "turn-c", &["command"])).unwrap();
    assert!(
        pipeline.next_notification().is_none(),
        "the same turn again"
    );
    submit(&pipeline, stop(SERVER_AGE + 2, "turn-d", &[])).unwrap();
    assert!(pipeline.next_notification().is_some());
}

fn status(configuration: &str, session: &str, used: f64, resets: u64) -> Vec<u8> {
    let mut report = klauvie_adapters::parse_status_line(
        format!(
            r#"{{"session_id":"{session}","session_name":"Fix the parser","rate_limits":{{
                "five_hour":{{"used_percentage":{used},"resets_at":{resets}}}}}}}"#
        )
        .as_bytes(),
    )
    .unwrap();
    report.configuration = configuration_from_argument(configuration);
    klauvie_adapters::encode_status(&report).unwrap()
}

#[test]
fn a_status_report_reaches_storage_only_for_an_approved_claude_configuration() {
    use klauvie_domain::{UsageLevel, UsageNotice};

    let (_temp, path, writer) = fixture();
    submit(&writer, event("s", EventKind::Stop, Some(1))).unwrap();
    let id = "a".repeat(64);
    let approve = |provider, id: &str| {
        let configuration = configuration_from_argument(id).unwrap();
        PanelTrust::approve(provider, configuration, vec![PanelCapability::Stop], true).unwrap()
    };
    let other = "b".repeat(64);
    let receiver = PersistentEventReceiver::new(
        writer,
        vec![
            approve(Provider::Claude, &id),
            approve(Provider::Codex, &other),
        ],
    );
    let runtime = Builder::new_current_thread().build().unwrap();
    let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let send = |body: &[u8], at| {
        runtime
            .block_on(receiver.accept_authenticated(body, at))
            .unwrap()
            .0
    };
    let resets = 1_800_003_600;
    // Unknown, belonging to another provider, or not naming a configuration at all.
    for wrong in [&"c".repeat(64), &other, &String::new()] {
        assert_eq!(send(&status(wrong, "s", 91.0, resets), now), Ack::Rejected);
    }
    let revision = |expected: u32| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let storage = Storage::open(&path).unwrap();
            let usage = storage.usage().unwrap();
            let share = usage.first().map_or(0, |account| {
                u32::from(account.windows[0].window.used.hundredths())
            });
            if share == expected {
                return usage;
            }
            assert!(Instant::now() < deadline, "{share} is not {expected}");
            thread::sleep(Duration::from_millis(5));
        }
    };
    assert!(revision(0).is_empty());
    assert_eq!(send(&status(&id, "s", 91.0, resets), now), Ack::Queued);
    let usage = revision(9_100);
    assert_eq!(usage[0].account.as_str(), id);
    let coordinator = receiver.coordinator();
    let deadline = Instant::now() + Duration::from_secs(5);
    let notice = loop {
        if let Some(notice) = coordinator.next_usage_notice() {
            break notice;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(notice.notice, UsageNotice::Reached(UsageLevel::Ninety));
    // An older copy from another session changes nothing; a later value does, without a new notice.
    assert_eq!(send(&status(&id, "t", 80.0, resets), now), Ack::Queued);
    assert_eq!(send(&status(&id, "s", 92.0, resets), now), Ack::Queued);
    revision(9_200);
    // Neither report touched a session, an event or a notification.
    let mut coordinator = receiver.into_coordinator();
    assert_eq!(coordinator.status().last_committed_receipt, Some(1));
    assert!(coordinator.next_usage_notice().is_none());
    coordinator.shutdown().unwrap();
    let storage = Storage::open(&path).unwrap();
    assert_eq!(storage.events_after(None, None, 10).unwrap().len(), 1);
    drop(storage);

    // After a restart the stored level is not announced again.
    coordinator = start(&path);
    let receiver = PersistentEventReceiver::new(coordinator, vec![approve(Provider::Claude, &id)]);
    let ack = runtime.block_on(receiver.accept_authenticated(&status(&id, "s", 93.0, resets), now));
    assert_eq!(ack.unwrap().0, Ack::Queued);
    revision(9_300);
    assert!(receiver.coordinator().next_usage_notice().is_none());
}

#[test]
fn every_title_of_one_reading_is_stored_and_unknown_sessions_are_skipped() {
    let (_temp, path, pipeline) = fixture();
    let key = |number: usize| SessionKey {
        provider: Provider::Claude,
        session_id: SessionId::new(&format!("s{number}")).unwrap(),
    };
    for number in 0..24 {
        let input = event(
            &format!("s{number}"),
            EventKind::Stop,
            Some(number as u64 + 1),
        );
        submit(&pipeline, input).unwrap();
    }
    let title = |number: usize| SessionTitle::new(&format!("Title {number}")).unwrap();
    // The first one was never seen. It must not cost the others their title.
    let titles = std::iter::once(99)
        .chain(0..24)
        .map(|number| (key(number), title(number)))
        .collect();
    pipeline
        .submit_report(ProviderReport {
            titles,
            usage: None,
        })
        .unwrap();
    let stored = |number| {
        let storage = Storage::open(&path).unwrap();
        let session = storage.last_known_session(&key(number)).unwrap();
        session.and_then(|session| session.label.title)
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    while stored(0).is_none() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    // One transaction: once the first is there, all of them are.
    for number in 0..24 {
        assert_eq!(stored(number), Some(title(number)));
    }
    assert_eq!(stored(99), None);
}

/// A question asked in plain text while a command runs is stored like any other question, but
/// without its text. A restart neither repeats it nor loses the finish that follows.
#[test]
fn a_question_in_text_survives_a_restart_without_its_text() {
    let stop = |tick, turn, tasks: Vec<BackgroundTask>, asks| {
        let mut value = turned(EventKind::Stop, tick, Some(turn));
        value.agents.background = Some(Vec::new());
        value.agents.tasks = TaskReport::InFlight(tasks);
        value.asks_in_text = asks;
        value
    };
    let command = || BackgroundTask {
        id: AgentId::new("command").unwrap(),
        kind: TaskKind::Shell,
    };
    let asked = NotificationKind::NeedsAttention(AttentionKind::Question);
    let question = AgentState::NeedsAttention(AttentionKind::Question);
    let (_temp, path, pipeline) = fixture();
    let key = turned(WORKING, 1, None).session_key().unwrap();
    submit(&pipeline, stop(1, "turn-a", vec![command()], true)).unwrap();
    assert_eq!(pipeline.next_notification().unwrap().kind, asked);
    pipeline.shutdown().unwrap();

    let storage = Storage::open(&path).unwrap();
    let stored = storage
        .notifications_after(NotificationView::Active, None, 20)
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].kind, asked);
    assert_eq!(stored[0].content, None, "no text is kept");
    drop(storage);

    let pipeline = start(&path);
    submit(&pipeline, stop(2, "turn-a", vec![command()], true)).unwrap();
    assert!(pipeline.next_notification().is_none(), "the same question");
    assert_eq!(pipeline.session(&key).unwrap().state, question);

    // An answer and the next question can arrive before the answer is stored.
    let answer = turned(WORKING, 3, Some("turn-b"));
    drop(
        pipeline
            .submit(answer, SignalEvidence::ApprovedSource)
            .unwrap(),
    );
    submit(&pipeline, stop(4, "turn-b", vec![command()], true)).unwrap();
    assert_eq!(pipeline.next_notification().unwrap().kind, asked);

    submit(&pipeline, stop(5, "turn-c", Vec::new(), false)).unwrap();
    assert_eq!(
        pipeline.next_notification().unwrap().kind,
        NotificationKind::ReadyToReview
    );
}
