use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

use klauvie_core::{NotificationKind, NotificationPriority, SignalEvidence};
use klauvie_domain::{
    Activity, ActivityCategory, ActivityObservation, AgentId, AgentKind, AgentName, AgentState,
    AttentionKind, ConfigurationId, EventIdentity, EventKind, NormalizedEvent, Provider,
    ProviderEventId, RunningAgent, RunningTask, Session, SessionId, SessionKey, SessionLifecycle,
    SessionMetadata, SessionName, TaskKind, WorkspaceId,
};
use klauvie_storage::{
    CLEANUP_CHUNK, DashboardOverview, EventInsert, ForgetScope, NotificationView, OverviewRequest,
    RetentionDays, SCHEMA_VERSION, Sections, Storage, StorageError,
};
use rusqlite::{Connection, ErrorCode};

fn fixture() -> (tempfile::TempDir, PathBuf, Storage) {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("veri klasörü – データ");
    let storage = Storage::open(&directory).unwrap();
    (root, directory, storage)
}

fn db(directory: &Path) -> Connection {
    Connection::open(directory.join("klauvie.db")).unwrap()
}

fn key(provider: Provider, id: &str) -> SessionKey {
    SessionKey {
        provider,
        session_id: SessionId::new(id).unwrap(),
    }
}

fn event(key: &SessionKey, kind: EventKind, offset: u64) -> NormalizedEvent {
    NormalizedEvent {
        provider: key.provider,
        session_id: Some(key.session_id.clone()),
        metadata: SessionMetadata {
            configuration: Some(ConfigurationId::new("synthetic-config").unwrap()),
            workspace: Some(WorkspaceId::new("C:/Sentetik/Proje — 日本語").unwrap()),
        },
        kind,
        identity: EventIdentity::Missing,
        received_at: UNIX_EPOCH + Duration::from_micros(offset),
        trusted_occurred_at: None,
        trusted_sequence: None,
        turn: None,
        agents: Default::default(),
        asks_in_text: false,
    }
}

fn session(event: &NormalizedEvent, state: AgentState) -> Session {
    Session {
        key: event.session_key().unwrap(),
        metadata: event.metadata.clone(),
        lifecycle: SessionLifecycle::Observed,
        state,
        last_seen_at: event.received_at,
        state_changed_at: Some(event.received_at),
        last_activity: None,
        agents: Vec::new(),
        tasks: Vec::new(),
    }
}

fn inserted(result: EventInsert) -> i64 {
    match result {
        EventInsert::Inserted(receipt) => receipt,
        EventInsert::Duplicate(_) => panic!("event should be new"),
    }
}

#[test]
fn initializes_schema_and_reopens_unicode_path_with_data() {
    let (_root, path, mut storage) = fixture();
    assert_eq!(storage.retention_days().unwrap(), RetentionDays::Seven);
    let session_key = key(Provider::Claude, "same-session");
    let mut first = event(&session_key, EventKind::Stop, 123);
    first.trusted_occurred_at = Some(UNIX_EPOCH - Duration::from_micros(50));
    first.trusted_sequence = Some(17);
    let snapshot = session(&first, AgentState::ReadyToReview);
    let receipt = storage
        .transaction(|tx| {
            let receipt = inserted(tx.insert_event(&first, SignalEvidence::LiveVerified)?);
            tx.save_session(&snapshot)?;
            tx.insert_notification(
                receipt,
                &session_key,
                NotificationKind::ReadyToReview,
                first.received_at,
            )?;
            tx.set_retention_days(RetentionDays::Thirty)?;
            Ok(receipt)
        })
        .unwrap();
    drop(storage);

    let mut reopened = Storage::open(&path).unwrap();
    let connection = db(&path);
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    let migrations: i64 = connection
        .query_row("SELECT count(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .unwrap();
    let vacuum: i64 = connection
        .pragma_query_value(None, "auto_vacuum", |row| row.get(0))
        .unwrap();
    let mode: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    assert_eq!(
        (version, migrations, vacuum, mode.as_str()),
        (SCHEMA_VERSION, SCHEMA_VERSION, 2, "wal")
    );
    assert_eq!(reopened.retention_days().unwrap(), RetentionDays::Thirty);
    assert_eq!(
        reopened
            .last_known_session(&session_key)
            .unwrap()
            .unwrap()
            .session,
        snapshot
    );
    let saved = reopened.event(receipt).unwrap().unwrap();
    assert_eq!(saved.evidence, SignalEvidence::LiveVerified);
    assert_eq!(saved.received_at, first.received_at);
    assert_eq!(saved.trusted_occurred_at, first.trusted_occurred_at);
    assert_eq!(saved.trusted_sequence, Some(17));
    assert_eq!(
        reopened.notification(receipt).unwrap().unwrap().session,
        session_key
    );
    assert_eq!(
        reopened.notification(receipt).unwrap().unwrap().priority,
        NotificationPriority::P2
    );

    let second = event(&session_key, EventKind::Stop, 20);
    let next = reopened
        .transaction(|tx| {
            let next = inserted(tx.insert_event(&second, SignalEvidence::LiveVerified)?);
            tx.save_session(&session(&second, AgentState::Unknown))?;
            Ok(next)
        })
        .unwrap();
    assert!(next > receipt);
    assert_eq!(
        reopened
            .last_known_session(&session_key)
            .unwrap()
            .unwrap()
            .session,
        snapshot
    );
    assert_eq!(
        reopened
            .events_after(Some(&session_key), Some(receipt), 1)
            .unwrap()[0]
            .receipt_order,
        next
    );

    connection
        .execute("DELETE FROM notifications WHERE receipt_order = ?1", [next])
        .unwrap();
    connection
        .execute(
            "DELETE FROM session_events WHERE receipt_order = ?1",
            [next],
        )
        .unwrap();
    let latest = reopened
        .transaction(|tx| tx.insert_event(&second, SignalEvidence::LiveVerified))
        .unwrap();
    assert!(inserted(latest) > next);
}

#[test]
fn notification_read_and_dismissal_are_independent_and_cursor_paged() {
    let (_root, _, mut storage) = fixture();
    let session_key = key(Provider::Claude, "session");
    let kind = NotificationKind::NeedsAttention(AttentionKind::Question);
    let input = event(
        &session_key,
        EventKind::Attention(AttentionKind::Question),
        500,
    );
    let saved = session(&input, AgentState::NeedsAttention(AttentionKind::Question));
    let (first, second) = storage
        .transaction(|tx| {
            tx.save_session(&saved)?;
            let first = inserted(tx.insert_event(&input, SignalEvidence::LiveVerified)?);
            let second = inserted(tx.insert_event(&input, SignalEvidence::LiveVerified)?);
            for receipt in [first, second] {
                tx.insert_notification(receipt, &session_key, kind, input.received_at)?;
            }
            Ok((first, second))
        })
        .unwrap();
    let noted = input.received_at + Duration::from_micros(10);
    storage
        .transaction(|tx| {
            assert!(tx.mark_notification_read(first, noted)?);
            assert!(!tx.mark_notification_read(first, noted + Duration::from_secs(1))?);
            assert!(tx.dismiss_notification(second, noted)?);
            Ok(())
        })
        .unwrap();

    let active = storage
        .notifications_after(NotificationView::Active, None, 20)
        .unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].receipt_order, first);
    assert_eq!(active[0].read_at, Some(noted));
    assert_eq!(active[0].dismissed_at, None);
    assert_eq!(active[0].priority, NotificationPriority::P1);
    let history = storage
        .notifications_after(NotificationView::History, Some(first), 1)
        .unwrap();
    assert_eq!(history[0].receipt_order, second);
    assert_eq!(history[0].read_at, None);
    assert_eq!(history[0].dismissed_at, Some(noted));
    assert_eq!(
        storage
            .last_known_session(&session_key)
            .unwrap()
            .unwrap()
            .session,
        saved
    );
}

#[test]
fn rollback_and_foreign_keys_prevent_partial_or_cross_session_records() {
    let (_root, _, mut storage) = fixture();
    let left = key(Provider::Claude, "one");
    let right = key(Provider::Codex, "one");
    let stop = event(&left, EventKind::Stop, 1);
    let wrong_session = storage.transaction(|tx| {
        tx.save_session(&session(&stop, AgentState::ReadyToReview))?;
        tx.set_retention_days(RetentionDays::Thirty)?;
        let receipt = inserted(tx.insert_event(&stop, SignalEvidence::LiveVerified)?);
        tx.insert_notification(
            receipt,
            &right,
            NotificationKind::ReadyToReview,
            stop.received_at,
        )
    });
    assert_eq!(
        wrong_session,
        Err(StorageError::InvalidInput("notification event association"))
    );
    assert!(storage.last_known_session(&left).unwrap().is_none());
    assert!(storage.events_after(None, None, 50).unwrap().is_empty());
    assert_eq!(storage.retention_days().unwrap(), RetentionDays::Seven);
    assert_eq!(
        storage.transaction(|tx| tx.insert_event(&stop, SignalEvidence::ObservedOnly)),
        Err(StorageError::Database(ErrorCode::ConstraintViolation))
    );
    assert!(storage.events_after(None, None, 50).unwrap().is_empty());
}

/// The closing message of a `Stop` can ask something, but a permission never comes from one.
#[test]
fn a_stop_can_carry_a_question_but_no_permission() {
    let (_root, _, mut storage) = fixture();
    let session_key = key(Provider::Claude, "one");
    let mut store = |attention, offset| {
        let stop = event(&session_key, EventKind::Stop, offset);
        storage.transaction(|tx| {
            tx.save_session(&session(&stop, AgentState::NeedsAttention(attention)))?;
            let receipt = inserted(tx.insert_event(&stop, SignalEvidence::LiveVerified)?);
            let kind = NotificationKind::NeedsAttention(attention);
            tx.insert_notification(receipt, &session_key, kind, stop.received_at)
        })
    };
    assert_eq!(store(AttentionKind::Question, 1), Ok(()));
    for attention in [AttentionKind::Permission, AttentionKind::Other] {
        assert_eq!(
            store(attention, 2),
            Err(StorageError::InvalidInput("notification event association"))
        );
    }
}

#[test]
fn provider_ids_are_scoped_and_anonymous_events_are_never_merged() {
    let (_root, _, mut storage) = fixture();
    let mut original_receipt = 0;
    storage
        .transaction(|tx| {
            for session_key in [
                key(Provider::Claude, "same"),
                key(Provider::Codex, "same"),
                key(Provider::Claude, "other"),
            ] {
                let mut event = event(&session_key, EventKind::Stop, 15);
                event.identity = EventIdentity::TrustedProvider(
                    ProviderEventId::new("trusted-synthetic").unwrap(),
                );
                let receipt = inserted(tx.insert_event(&event, SignalEvidence::LiveVerified)?);
                tx.save_session(&session(&event, AgentState::ReadyToReview))?;
                assert_eq!(
                    tx.insert_event(&event, SignalEvidence::ObservedOnly)?,
                    EventInsert::Duplicate(receipt)
                );
                if original_receipt == 0 {
                    original_receipt = receipt;
                }
            }
            let mut unknown = event(&key(Provider::Claude, "unused"), EventKind::Stop, 15);
            unknown.session_id = None;
            unknown.identity = EventIdentity::Local(1);
            assert_ne!(
                inserted(tx.insert_event(&unknown, SignalEvidence::ObservedOnly)?),
                inserted(tx.insert_event(&unknown, SignalEvidence::ObservedOnly)?)
            );
            Ok(())
        })
        .unwrap();
    let first_page = storage.last_known_sessions(None, 2).unwrap();
    assert_eq!(first_page.len(), 2);
    assert_eq!(
        storage
            .last_known_sessions(Some(first_page[1].id), 3)
            .unwrap()
            .len(),
        1
    );
    let events = storage.events_after(None, None, 20).unwrap();
    assert_eq!(events.len(), 5);
    assert_eq!(events[0].receipt_order, original_receipt);
    assert!(
        events[3..]
            .iter()
            .all(|event| event.session_id.is_none() && event.trusted_provider_event_id.is_none())
    );
}

#[test]
fn rejects_newer_and_altered_schemas_without_recreating_them() {
    let (_root, path, storage) = fixture();
    drop(storage);
    let file = path.join("klauvie.db");
    let raw = db(&path);
    raw.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    drop(raw);
    let before = fs::read(&file).unwrap();
    assert!(matches!(
        Storage::open(&path),
        Err(StorageError::UnsupportedSchema(version)) if version == SCHEMA_VERSION + 1
    ));
    assert_eq!(fs::read(&file).unwrap(), before);

    let raw = db(&path);
    raw.pragma_update(None, "user_version", SCHEMA_VERSION)
        .unwrap();
    raw.execute_batch("DROP INDEX notifications_active")
        .unwrap();
    drop(raw);
    let before = fs::read(&file).unwrap();
    assert!(matches!(
        Storage::open(&path),
        Err(StorageError::InvalidSchema)
    ));
    assert_eq!(fs::read(&file).unwrap(), before);
}

#[test]
fn invalid_input_and_free_form_tool_text_do_not_enter_storage() {
    let (_root, path, mut storage) = fixture();
    let activity = Activity {
        category: ActivityCategory::ToolActivity,
        tool_name: Some("SYNTHETIC_PRIVATE_TOOL_TEXT"),
    };
    let mut input = event(
        &key(Provider::Codex, "session"),
        EventKind::Activity(activity),
        20,
    );
    input.identity = EventIdentity::Local(1234);
    let saved = storage
        .transaction(|tx| {
            let mut latest = session(&input, AgentState::ActivityObserved);
            latest.last_activity = Some(ActivityObservation {
                activity,
                received_at: input.received_at,
            });
            tx.save_session(&latest)?;
            tx.insert_event(&input, SignalEvidence::ObservedOnly)
        })
        .unwrap();
    let saved = storage.event(inserted(saved)).unwrap().unwrap();
    assert_eq!(
        saved.kind,
        EventKind::Activity(Activity {
            tool_name: None,
            ..activity
        })
    );
    assert!(saved.trusted_provider_event_id.is_none());
    let snapshot = storage
        .last_known_session(&input.session_key().unwrap())
        .unwrap()
        .unwrap();
    assert!(
        snapshot
            .session
            .last_activity
            .unwrap()
            .activity
            .tool_name
            .is_none()
    );

    input.trusted_sequence = Some(u64::MAX);
    assert!(matches!(
        storage.transaction(|tx| tx.insert_event(&input, SignalEvidence::ObservedOnly)),
        Err(StorageError::InvalidInput("provider sequence"))
    ));
    assert!(matches!(
        storage.events_after(None, None, 501),
        Err(StorageError::InvalidInput("page limit"))
    ));
    drop(storage);
    let bytes = fs::read(path.join("klauvie.db")).unwrap();
    assert!(
        !bytes
            .windows(b"SYNTHETIC_PRIVATE_TOOL_TEXT".len())
            .any(|w| w == b"SYNTHETIC_PRIVATE_TOOL_TEXT")
    );
}

#[test]
fn running_agents_survive_a_restart_and_follow_the_newest_snapshot() {
    let (_root, path, mut storage) = fixture();
    let session_key = key(Provider::Claude, "busy-parent");
    let agent = |id: &str, kind, name: Option<&str>| RunningAgent {
        id: AgentId::new(id).unwrap(),
        kind,
        name: name.map(|name| AgentName::new(name).unwrap()),
    };
    let busy = event(&session_key, EventKind::Stop, 100);
    let mut snapshot = session(&busy, AgentState::ActivityObserved);
    snapshot.agents = vec![
        agent("agent-b", AgentKind::Subagent, Some("Explore")),
        agent("agent-a", AgentKind::Workflow, None),
    ];
    storage
        .transaction(|tx| tx.save_session(&snapshot))
        .unwrap();
    drop(storage);

    let mut reopened = Storage::open(&path).unwrap();
    let saved = reopened.last_known_session(&session_key).unwrap().unwrap();
    assert_eq!(saved.session.agents, snapshot.agents);
    assert_eq!(
        reopened.last_known_sessions(None, 10).unwrap()[0].session,
        snapshot
    );

    // An older snapshot cannot replace the newer agent list.
    let stale = session(
        &event(&session_key, EventKind::Stop, 50),
        AgentState::ReadyToReview,
    );
    reopened.transaction(|tx| tx.save_session(&stale)).unwrap();
    assert_eq!(
        reopened
            .last_known_session(&session_key)
            .unwrap()
            .unwrap()
            .session
            .agents,
        snapshot.agents
    );

    // A newer finished snapshot clears them.
    let finished = session(
        &event(&session_key, EventKind::Stop, 200),
        AgentState::ReadyToReview,
    );
    reopened
        .transaction(|tx| tx.save_session(&finished))
        .unwrap();
    assert!(
        reopened
            .last_known_session(&session_key)
            .unwrap()
            .unwrap()
            .session
            .agents
            .is_empty()
    );

    let mut crowded = finished.clone();
    crowded.agents = (0..9)
        .map(|index| agent(&format!("agent-{index}"), AgentKind::Subagent, None))
        .collect();
    assert!(matches!(
        reopened.transaction(|tx| tx.save_session(&crowded)),
        Err(StorageError::InvalidInput(_))
    ));
}

#[test]
fn background_tasks_survive_a_restart_and_follow_the_newest_snapshot() {
    let (_root, path, mut storage) = fixture();
    let session_key = key(Provider::Claude, "building");
    let task = |id: &str, kind, second, independent| RunningTask {
        id: AgentId::new(id).unwrap(),
        kind,
        since: UNIX_EPOCH + Duration::from_secs(second),
        independent,
    };
    let mut snapshot = session(
        &event(&session_key, EventKind::Stop, 100),
        AgentState::ActivityObserved,
    );
    snapshot.tasks = vec![
        task("server", TaskKind::Shell, 10, true),
        task("agent-a", TaskKind::Agent, 90, false),
        task("log", TaskKind::Other, 100, false),
    ];
    storage
        .transaction(|tx| tx.save_session(&snapshot))
        .unwrap();
    drop(storage);

    let mut reopened = Storage::open(&path).unwrap();
    let read = |storage: &Storage| {
        let saved = storage.last_known_session(&session_key).unwrap().unwrap();
        saved.session
    };
    assert_eq!(read(&reopened), snapshot);

    let stale = session(
        &event(&session_key, EventKind::Stop, 50),
        AgentState::ReadyToReview,
    );
    reopened.transaction(|tx| tx.save_session(&stale)).unwrap();
    assert_eq!(read(&reopened), snapshot);

    let mut finished = session(
        &event(&session_key, EventKind::Stop, 200),
        AgentState::ReadyToReview,
    );
    reopened
        .transaction(|tx| tx.save_session(&finished))
        .unwrap();
    assert!(read(&reopened).tasks.is_empty());

    finished.tasks = (0..17)
        .map(|index| task(&format!("task-{index}"), TaskKind::Shell, 1, false))
        .collect();
    assert!(matches!(
        reopened.transaction(|tx| tx.save_session(&finished)),
        Err(StorageError::InvalidInput(_))
    ));
}

#[test]
fn sessions_are_numbered_per_project_and_a_rename_outlives_provider_snapshots() {
    let (_root, path, mut storage) = fixture();
    let in_folder = |id: &str, folder: Option<&str>, at: u64| {
        let mut snapshot = session(
            &event(&key(Provider::Claude, id), EventKind::Stop, at),
            AgentState::ActivityObserved,
        );
        snapshot.metadata.workspace = folder.map(|folder| WorkspaceId::new(folder).unwrap());
        snapshot
    };
    let ordinal = |storage: &Storage, id: &str| {
        let saved = storage
            .last_known_session(&key(Provider::Claude, id))
            .unwrap()
            .unwrap();
        (
            saved.label.ordinal,
            saved.label.name.map(|name| name.to_string()),
        )
    };
    for snapshot in [
        in_folder("first", Some(r"C:\Work\App"), 100),
        in_folder("second", Some("c:/work/app/"), 110),
        in_folder("namesake", Some(r"D:\Clients\App"), 120),
        // The workspace is not known yet: numbered among sessions without one, then moved once.
        in_folder("late", None, 130),
    ] {
        storage
            .transaction(|tx| tx.save_session(&snapshot))
            .unwrap();
    }
    assert_eq!(ordinal(&storage, "first"), (Some(1), None));
    assert_eq!(ordinal(&storage, "second"), (Some(2), None));
    assert_eq!(ordinal(&storage, "namesake"), (Some(1), None));
    assert_eq!(ordinal(&storage, "late"), (Some(1), None));
    let late = in_folder("late", Some(r"C:\Work\App"), 140);
    storage.transaction(|tx| tx.save_session(&late)).unwrap();
    assert_eq!(ordinal(&storage, "late"), (Some(3), None));

    let name = SessionName::new("  Ödeme akışı  ").unwrap();
    assert!(
        storage
            .transaction(|tx| tx.rename_session(&key(Provider::Claude, "second"), Some(&name)))
            .unwrap()
    );
    assert!(
        !storage
            .transaction(|tx| tx.rename_session(&key(Provider::Claude, "missing"), Some(&name)))
            .unwrap()
    );
    // Later provider snapshots, stale or newer, keep the user's name and the number.
    for at in [105, 200] {
        let snapshot = in_folder("second", Some("c:/work/app/"), at);
        storage
            .transaction(|tx| tx.save_session(&snapshot))
            .unwrap();
    }
    drop(storage);
    let mut reopened = Storage::open(&path).unwrap();
    assert_eq!(
        ordinal(&reopened, "second"),
        (Some(2), Some("Ödeme akışı".to_owned()))
    );
    assert!(
        reopened
            .transaction(|tx| tx.rename_session(&key(Provider::Claude, "second"), None))
            .unwrap()
    );
    assert_eq!(ordinal(&reopened, "second"), (Some(2), None));
}

fn overview(storage: &Storage, live: &[SessionKey]) -> DashboardOverview {
    storage
        .dashboard_overview(&OverviewRequest {
            live,
            provider: None,
            windows: Sections {
                waiting: 50,
                review: 50,
                activity: 50,
                last_known: 50,
                other: 50,
            },
        })
        .unwrap()
}

fn listed(overview: &DashboardOverview) -> Vec<String> {
    let sections = &overview.sections;
    let mut ids: Vec<String> = [
        &sections.waiting,
        &sections.review,
        &sections.activity,
        &sections.last_known,
        &sections.other,
    ]
    .into_iter()
    .flat_map(|section| &section.sessions)
    .map(|item| item.record.session.key.session_id.as_str().to_owned())
    .collect();
    ids.sort();
    ids
}

#[test]
fn a_hidden_session_leaves_the_dashboard_until_it_is_seen_again() {
    let (_root, _, mut storage) = fixture();
    let save = |storage: &mut Storage, id: &str, at: u64| {
        let snapshot = session(
            &event(&key(Provider::Claude, id), EventKind::Stop, at),
            AgentState::ReadyToReview,
        );
        storage
            .transaction(|tx| tx.save_session(&snapshot))
            .unwrap();
    };
    save(&mut storage, "kept", 100);
    save(&mut storage, "hidden", 110);
    let hidden = key(Provider::Claude, "hidden");
    assert!(storage.transaction(|tx| tx.hide_session(&hidden)).unwrap());
    assert!(
        !storage
            .transaction(|tx| tx.hide_session(&key(Provider::Claude, "missing")))
            .unwrap()
    );
    let view = overview(&storage, &[]);
    assert_eq!(listed(&view), ["kept"]);
    assert_eq!(
        view.sessions.iter().map(|count| count.count).sum::<u64>(),
        1
    );
    // Hiding deletes nothing.
    assert!(storage.last_known_session(&hidden).unwrap().is_some());
    // A stale snapshot is not news; a later one shows the session again.
    save(&mut storage, "hidden", 105);
    assert_eq!(listed(&overview(&storage, &[])), ["kept"]);
    save(&mut storage, "hidden", 120);
    assert_eq!(listed(&overview(&storage, &[])), ["hidden", "kept"]);
}

#[test]
fn forgetting_history_deletes_only_finished_sessions_that_are_not_live() {
    let (_root, _, mut storage) = fixture();
    let ended = |id: &str, at: u64| {
        let input = event(&key(Provider::Codex, id), EventKind::Stop, at);
        let mut snapshot = session(&input, AgentState::ReadyToReview);
        snapshot.lifecycle = SessionLifecycle::Ended;
        (input, snapshot)
    };
    let (old_event, old) = ended("old", 100);
    let (live_event, live) = ended("live", 110);
    let open_event = event(&key(Provider::Codex, "open"), EventKind::Stop, 120);
    let open = session(&open_event, AgentState::ReadyToReview);
    let receipt = storage
        .transaction(|tx| {
            let mut receipt = 0;
            for (input, snapshot) in [
                (&old_event, &old),
                (&live_event, &live),
                (&open_event, &open),
            ] {
                tx.save_session(snapshot)?;
                receipt = inserted(tx.insert_event(input, SignalEvidence::LiveVerified)?);
                tx.insert_notification(
                    receipt,
                    &snapshot.key,
                    NotificationKind::ReadyToReview,
                    input.received_at,
                )?;
            }
            // Several events for the old session, so the run needs more than one chunk.
            for _ in 0..CLEANUP_CHUNK {
                tx.insert_event(&old_event, SignalEvidence::ObservedOnly)?;
            }
            Ok(receipt)
        })
        .unwrap();
    let scope = storage.begin_forget_history().unwrap();
    // Seen after the run began: stays, even though it has ended too.
    let (_, late) = ended("late", 200);
    storage.transaction(|tx| tx.save_session(&late)).unwrap();
    let keep = [live.key.clone()];
    let mut removed = Vec::new();
    let mut steps = 0;
    loop {
        let step = storage.forget_step(&scope, &keep, CLEANUP_CHUNK).unwrap();
        removed.extend(step.removed_sessions);
        steps += 1;
        if !step.more {
            break;
        }
    }
    assert!(steps > 1);
    assert_eq!(removed, std::slice::from_ref(&old.key));
    assert!(storage.last_known_session(&old.key).unwrap().is_none());
    for kept in [&live.key, &open.key, &late.key] {
        assert!(storage.last_known_session(kept).unwrap().is_some());
    }
    // The open session's notification is untouched.
    let notifications = storage
        .notifications_after(NotificationView::Active, None, 20)
        .unwrap();
    assert!(
        notifications
            .iter()
            .any(|item| item.receipt_order == receipt)
    );
    assert_eq!(notifications.len(), 2);

    // One session: only a finished one that is not live.
    for target in [&open.key, &live.key] {
        let step = storage
            .forget_step(&ForgetScope::Session(target.clone()), &keep, CLEANUP_CHUNK)
            .unwrap();
        assert!(step.removed_sessions.is_empty() && step.removed_events.is_empty());
    }
    let step = storage
        .forget_step(
            &ForgetScope::Session(late.key.clone()),
            &keep,
            CLEANUP_CHUNK,
        )
        .unwrap();
    assert_eq!(step.removed_sessions, std::slice::from_ref(&late.key));
    assert!(
        storage
            .forget_step(&ForgetScope::Session(old.key.clone()), &[], 0)
            .is_err()
    );
}
