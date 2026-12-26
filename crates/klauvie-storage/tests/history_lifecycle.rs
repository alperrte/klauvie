use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use klauvie_core::{NotificationKind, NotificationPriority, SignalEvidence};
use klauvie_domain::{
    Activity, ActivityCategory, AgentState, AttentionKind, EventIdentity, EventKind,
    NormalizedEvent, Provider, Session, SessionId, SessionKey, SessionLifecycle, SessionMetadata,
    WorkspaceId,
};
use klauvie_storage::{
    BackupOutcome, DeleteConsent, DismissalFilter, EventHistoryFilter, EventInsert, HistoryFilter,
    NotificationHistoryFilter, ReadFilter, RetentionDays, RuntimeLease, Storage, StorageError,
    WriteTransaction,
};

const NORMAL: EventKind = EventKind::Activity(Activity {
    category: ActivityCategory::ToolActivity,
    tool_name: None,
});
const QUESTION: EventKind = EventKind::Attention(AttentionKind::Question);
const PERMISSION: EventKind = EventKind::Attention(AttentionKind::Permission);
const P1: NotificationKind = NotificationKind::NeedsAttention(AttentionKind::Question);
const P1_PERMISSION: NotificationKind = NotificationKind::NeedsAttention(AttentionKind::Permission);
const P2: NotificationKind = NotificationKind::ReadyToReview;

fn day(day: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(day * 86_400)
}

fn setup() -> (tempfile::TempDir, PathBuf, Storage) {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("private");
    let storage = Storage::open(&path).unwrap();
    (temp, path, storage)
}

fn key(provider: Provider, id: &str) -> SessionKey {
    SessionKey {
        provider,
        session_id: SessionId::new(id).unwrap(),
    }
}

fn write(
    tx: &WriteTransaction<'_>,
    key: &SessionKey,
    workspace: &str,
    received: SystemTime,
    kind: EventKind,
    notification: Option<NotificationKind>,
) -> klauvie_storage::Result<i64> {
    let metadata = SessionMetadata {
        configuration: None,
        workspace: Some(WorkspaceId::new(workspace).unwrap()),
    };
    let event = NormalizedEvent {
        provider: key.provider,
        session_id: Some(key.session_id.clone()),
        metadata: metadata.clone(),
        kind,
        identity: EventIdentity::Missing,
        received_at: received,
        trusted_occurred_at: Some(day(100)),
        trusted_sequence: None,
        turn: None,
        agents: Default::default(),
        asks_in_text: false,
    };
    tx.save_session(&Session {
        key: key.clone(),
        metadata,
        lifecycle: SessionLifecycle::Observed,
        state: AgentState::ReadyToReview,
        last_activity: None,
        last_seen_at: received,
        state_changed_at: Some(received),
        agents: Vec::new(),
        tasks: Vec::new(),
    })?;
    let EventInsert::Inserted(receipt) = tx.insert_event(&event, SignalEvidence::LiveVerified)?
    else {
        panic!("fixture events have no deduplication identity");
    };
    if let Some(kind) = notification {
        tx.insert_notification(receipt, key, kind, received)?;
    }
    Ok(receipt)
}

fn backup(storage: &mut Storage, time: SystemTime) -> klauvie_storage::RoutineBackup {
    match storage.backup_if_due(time, || false).unwrap() {
        BackupOutcome::Created(backup) => backup,
        other => panic!("expected a published backup, got {other:?}"),
    }
}

#[test]
fn retention_protects_minimum_active_dependencies_and_expires_exact_utc_boundary() {
    let (_tmp, path, mut storage) = setup();
    let same = key(Provider::Claude, "protected");
    let gone = key(Provider::Claude, "empty");
    let fresh = key(Provider::Codex, "fresh");
    let (unread, read, stop, dismissed, normal, old, edge, new) = storage
        .transaction(|tx| {
            let unread = write(tx, &same, "a", day(10), QUESTION, Some(P1))?;
            let read = write(tx, &same, "a", day(10), PERMISSION, Some(P1_PERMISSION))?;
            let stop = write(tx, &same, "a", day(10), EventKind::Stop, Some(P2))?;
            let dismissed = write(tx, &same, "a", day(10), EventKind::Stop, Some(P2))?;
            tx.mark_notification_read(read, day(11))?;
            tx.dismiss_notification(dismissed, day(12))?;
            let normal = write(tx, &same, "a", day(11), NORMAL, None)?;
            let old = write(tx, &gone, "b", day(11), NORMAL, None)?;
            let edge = write(tx, &fresh, "b", day(13), NORMAL, None)?;
            let new = write(
                tx,
                &fresh,
                "b",
                day(13) + Duration::from_micros(1),
                NORMAL,
                None,
            )?;
            Ok((unread, read, stop, dismissed, normal, old, edge, new))
        })
        .unwrap();

    let mut removed = Vec::new();
    let mut removed_sessions = Vec::new();
    loop {
        let step = storage.retention_step(day(20), 2).unwrap();
        assert!(step.removed_events.len() + step.removed_sessions.len() <= 2);
        removed.extend(step.removed_events);
        removed_sessions.extend(step.removed_sessions);
        if !step.more {
            break;
        }
    }
    removed.sort_unstable();
    assert_eq!(removed, [dismissed, normal, old, edge]);
    assert_eq!(removed_sessions, [gone]);
    drop(storage);

    let mut storage = Storage::open(&path).unwrap();
    let surviving = storage.events_after(Some(&same), None, 50).unwrap();
    assert_eq!(
        surviving
            .iter()
            .map(|event| event.receipt_order)
            .collect::<Vec<_>>(),
        [unread, read, stop]
    );
    assert!(storage.last_known_session(&same).unwrap().is_some());
    assert!(storage.event(new).unwrap().is_some());
    assert!(storage.notification(dismissed).unwrap().is_none());
    assert_eq!(storage.notification(unread).unwrap().unwrap().read_at, None);
    assert_eq!(
        storage.notification(read).unwrap().unwrap().read_at,
        Some(day(11))
    );
    assert_eq!(
        storage.notification(stop).unwrap().unwrap().priority,
        NotificationPriority::P2
    );
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    let fk_errors: i64 = raw
        .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(fk_errors, 0);
    let next = storage
        .transaction(|tx| write(tx, &same, "a", day(20), NORMAL, None))
        .unwrap();
    assert!(next > new);
}

#[test]
fn tightening_retention_removes_routine_backups_and_requires_cleanup_before_replacement() {
    let (_temp, path, mut storage) = setup();
    let key = key(Provider::Claude, "old-history");
    let (exact, medium) = storage
        .transaction(|tx| {
            tx.set_retention_days(RetentionDays::Thirty)?;
            Ok((
                write(tx, &key, "project", day(10), NORMAL, None)?,
                write(tx, &key, "project", day(20), NORMAL, None)?,
            ))
        })
        .unwrap();
    let first = storage.retention_step(day(40), 20).unwrap();
    assert_eq!(first.removed_events, [exact]);
    assert!(storage.event(medium).unwrap().is_some());

    let old_backup = backup(&mut storage, day(40));
    let mut second_handle = Storage::open(&path).unwrap();
    storage
        .transaction(|tx| {
            tx.set_retention_days(RetentionDays::Seven)?;
            assert_eq!(
                second_handle.backup_if_due(day(40), || false),
                Err(StorageError::Busy)
            );
            Ok(())
        })
        .unwrap();
    assert!(!old_backup.path.exists());
    assert_eq!(
        storage.backup_if_due(day(40), || false).unwrap(),
        BackupOutcome::Deferred
    );
    assert_eq!(
        storage.retention_step(day(40), 20).unwrap().removed_events,
        [medium]
    );
    let fresh_backup = backup(&mut storage, day(40));
    let raw = rusqlite::Connection::open(fresh_backup.path).unwrap();
    let count: i64 = raw
        .query_row("SELECT count(*) FROM session_events", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn lifecycle_rollback_keeps_events_when_session_cleanup_fails() {
    let (_tmp, path, mut storage) = setup();
    let key = key(Provider::Claude, "fail-at-session");
    let id = storage
        .transaction(|tx| write(tx, &key, "project", day(1), NORMAL, None))
        .unwrap();
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    raw.execute_batch(
        "CREATE TRIGGER fail_cleanup BEFORE DELETE ON sessions
         BEGIN SELECT raise(ABORT, 'synthetic test failure'); END;",
    )
    .unwrap();
    assert!(matches!(
        storage.retention_step(day(15), 20),
        Err(StorageError::Database(_))
    ));
    assert!(storage.event(id).unwrap().is_some());
    assert!(storage.last_known_session(&key).unwrap().is_some());
    raw.execute_batch("DROP TRIGGER fail_cleanup").unwrap();
    assert_eq!(
        storage
            .retention_step(day(15), 20)
            .unwrap()
            .removed_sessions,
        [key]
    );
}

#[test]
fn clear_activity_preserves_notifications_state_and_new_ingestion_but_invalidates_backups() {
    let (_tmp, path, mut storage) = setup();
    let key = key(Provider::Claude, "clear");
    let (active, dismissed, activity) = storage
        .transaction(|tx| {
            let active = write(tx, &key, "a", day(20), QUESTION, Some(P1))?;
            let dismissed = write(tx, &key, "a", day(20), EventKind::Stop, Some(P2))?;
            tx.dismiss_notification(dismissed, day(20))?;
            let activity = write(tx, &key, "a", day(20), NORMAL, None)?;
            Ok((active, dismissed, activity))
        })
        .unwrap();
    let backup_old = backup(&mut storage, day(20));
    let backup_second = backup(&mut storage, day(21));
    let recovery = path.join("pre-migration-Ab12Cd.db");
    fs::copy(&backup_old.path, &recovery).unwrap();
    let clear = storage.begin_clear_activity().unwrap();
    let new = storage
        .transaction(|tx| write(tx, &key, "a", day(20), NORMAL, None))
        .unwrap();
    let expected_state = storage.last_known_session(&key).unwrap();
    let result = storage.clear_activity_step(clear, 10).unwrap();
    assert_eq!(result.removed_events, [activity]);
    assert!(result.removed_sessions.is_empty());
    assert_eq!(storage.last_known_session(&key).unwrap(), expected_state);
    assert!(storage.notification(active).unwrap().is_some());
    assert!(
        storage
            .notification(dismissed)
            .unwrap()
            .unwrap()
            .dismissed_at
            .is_some()
    );
    assert!(storage.event(new).unwrap().is_some());
    assert!(!backup_old.path.exists());
    assert!(!backup_second.path.exists());
    assert!(recovery.exists());
    let replacement = backup(&mut storage, day(21));
    let raw = rusqlite::Connection::open(replacement.path).unwrap();
    let exists: bool = raw
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM session_events WHERE receipt_order = ?1)",
            [activity],
            |row| row.get(0),
        )
        .unwrap();
    assert!(!exists);
}

#[test]
fn routine_backup_includes_committed_wal_rotates_at_72_hours_and_aborts_before_publication() {
    let (_tmp, path, mut storage) = setup();
    let key = key(Provider::Claude, "backup-wal");
    storage
        .transaction(|tx| write(tx, &key, "a", day(20), NORMAL, None))
        .unwrap();
    assert!(storage.storage_size().unwrap().wal_bytes > 0);

    let mut polls = 0;
    assert_eq!(
        storage
            .backup_if_due(day(20), || {
                polls += 1;
                polls == 2
            })
            .unwrap(),
        BackupOutcome::Deferred
    );
    assert!(storage.routine_backups().unwrap().is_empty());
    assert!(fs::read_dir(&path).unwrap().all(|p| {
        !p.unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".daily-stage-")
    }));

    let first = backup(&mut storage, day(20));
    let copy = rusqlite::Connection::open(first.path.clone()).unwrap();
    let saved: String = copy
        .query_row(
            "SELECT provider_session_id FROM session_events",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(saved, "backup-wal");
    drop(copy);
    assert_eq!(
        storage
            .backup_if_due(day(20) + Duration::from_secs(4), || false)
            .unwrap(),
        BackupOutcome::NotDue
    );
    backup(&mut storage, day(21));
    backup(&mut storage, day(22));
    assert_eq!(storage.routine_backups().unwrap().len(), 3);
    backup(&mut storage, day(23));
    assert_eq!(
        storage
            .routine_backups()
            .unwrap()
            .iter()
            .map(|backup| backup.created_at)
            .collect::<Vec<_>>(),
        [day(21), day(22), day(23)]
    );
    assert!(!first.path.exists());
    assert_eq!(storage.events_after(None, None, 10).unwrap().len(), 1);
}

#[test]
fn external_delete_cannot_remove_data_between_runtime_lease_and_storage_open() {
    let (_tmp, path, mut storage) = setup();
    storage
        .transaction(|tx| tx.set_retention_days(RetentionDays::Thirty))
        .unwrap();
    let saved = backup(&mut storage, day(20));
    drop(storage);
    let lease = RuntimeLease::acquire(&path).unwrap().unwrap();
    assert!(RuntimeLease::acquire(&path).unwrap().is_none());
    assert_eq!(
        Storage::delete_all_local_data(&path, DeleteConsent::Confirmed),
        Err(StorageError::Busy)
    );
    assert!(saved.path.is_file());
    assert_eq!(
        Storage::open(lease.directory())
            .unwrap()
            .retention_days()
            .unwrap(),
        RetentionDays::Thirty
    );
    drop(lease);
    assert!(Storage::delete_all_local_data(&path, DeleteConsent::Confirmed).unwrap() >= 2);
}

#[test]
fn publication_collision_preserves_three_unexpired_routine_backups() {
    let (_tmp, path, mut storage) = setup();
    let first = backup(&mut storage, day(20));
    let stamp = |time: SystemTime| time.duration_since(UNIX_EPOCH).unwrap().as_micros();
    let name = |time| path.join(format!("daily-{}.db", stamp(time)));
    // Seed closely spaced copies to exercise the count cap independently of expiry.
    for offset in [4, 8] {
        fs::copy(
            &first.path,
            name(day(20) + Duration::from_secs(offset * 3600)),
        )
        .unwrap();
    }
    let previous = storage.routine_backups().unwrap();
    assert_eq!(previous.len(), 3);
    let target = name(day(22));
    let mut polls = 0;
    let failed = storage.backup_if_due(day(22), || {
        polls += 1;
        if polls == 2 {
            fs::write(&target, b"publish collision").unwrap();
        }
        false
    });
    assert_eq!(
        failed,
        Err(StorageError::Io(std::io::ErrorKind::AlreadyExists))
    );
    assert_eq!(fs::read(&target).unwrap(), b"publish collision");
    fs::remove_file(&target).unwrap();
    assert_eq!(storage.routine_backups().unwrap(), previous);
    assert!(fs::read_dir(&path).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".daily-stage-")
    }));

    let new = backup(&mut storage, day(22));
    let remaining = storage.routine_backups().unwrap();
    assert_eq!(remaining.len(), 3);
    assert_eq!(&remaining[..2], &previous[1..]);
    assert_eq!(remaining[2], new);
}

#[test]
fn unsafe_routine_backup_artifact_fails_without_touching_main_data() {
    let (_tmp, path, mut storage) = setup();
    let key = key(Provider::Claude, "backup-error");
    let id = storage
        .transaction(|tx| write(tx, &key, "a", day(20), NORMAL, None))
        .unwrap();
    let obstruction = path.join("daily-0.db");
    fs::create_dir(&obstruction).unwrap();
    assert_eq!(
        storage.backup_if_due(day(20), || false),
        Err(StorageError::InsecurePath)
    );
    assert!(obstruction.is_dir());
    assert!(storage.event(id).unwrap().is_some());
    assert!(storage.last_known_session(&key).unwrap().is_some());
}

#[test]
fn delete_all_checks_consent_live_handles_and_only_removes_managed_files() {
    let (_tmp, path, mut storage) = setup();
    let key = key(Provider::Claude, "delete");
    storage
        .transaction(|tx| {
            tx.set_retention_days(RetentionDays::Thirty)?;
            write(tx, &key, "a", day(20), QUESTION, Some(P1))
        })
        .unwrap();
    let routine = backup(&mut storage, day(20));
    let recovery = path.join("pre-migration-Ab12Cd.db");
    fs::copy(&routine.path, &recovery).unwrap();
    let sentinel = path.join("unrelated.txt");
    fs::write(&sentinel, b"untouched").unwrap();
    assert_eq!(
        Storage::delete_all_local_data(&path, DeleteConsent::Unconfirmed),
        Err(StorageError::ApprovalRequired)
    );
    assert_eq!(
        Storage::delete_all_local_data(&path, DeleteConsent::Confirmed),
        Err(StorageError::Busy)
    );
    assert!(routine.path.exists());
    assert!(storage.storage_size().unwrap().wal_bytes > 0);
    drop(storage);

    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    raw.execute_batch("BEGIN; SELECT count(*) FROM session_events;")
        .unwrap();
    assert_eq!(
        Storage::delete_all_local_data(&path, DeleteConsent::Confirmed),
        Err(StorageError::Busy)
    );
    drop(raw);

    assert!(Storage::delete_all_local_data(&path, DeleteConsent::Confirmed).unwrap() >= 3);
    assert!(sentinel.exists());
    assert!(!routine.path.exists());
    assert!(!recovery.exists());
    for name in ["klauvie.db", "klauvie.db-wal", "klauvie.db-shm"] {
        assert!(!path.join(name).exists());
    }
    assert_eq!(
        Storage::open(&path).unwrap().retention_days().unwrap(),
        RetentionDays::Seven
    );
}

#[test]
fn keyset_cursors_handle_equal_dates_new_ingestion_and_filter_combinations() {
    let (_tmp, _, mut storage) = setup();
    let claude = key(Provider::Claude, "one");
    let codex = key(Provider::Codex, "two");
    let (review1, attention1, review2, attention2) = storage
        .transaction(|tx| {
            let review1 = write(tx, &claude, "history", day(20), EventKind::Stop, Some(P2))?;
            let attention1 = write(tx, &claude, "history", day(20), QUESTION, Some(P1))?;
            let review2 = write(tx, &codex, "other", day(20), EventKind::Stop, Some(P2))?;
            let attention2 = write(
                tx,
                &claude,
                "history",
                day(20),
                PERMISSION,
                Some(P1_PERMISSION),
            )?;
            tx.mark_notification_read(attention2, day(20))?;
            tx.dismiss_notification(review1, day(20))?;
            Ok((review1, attention1, review2, attention2))
        })
        .unwrap();

    let event_query = EventHistoryFilter::default();
    let notification_query = NotificationHistoryFilter::default();
    let first_events = storage.event_history(&event_query, None, Some(2)).unwrap();
    let first_notices = storage
        .notification_history(&notification_query, None, Some(1))
        .unwrap();
    let first_sessions = storage
        .session_history(&HistoryFilter::default(), None, Some(1))
        .unwrap();
    assert_eq!(
        first_events
            .records
            .iter()
            .map(|e| e.receipt_order)
            .collect::<Vec<_>>(),
        [attention2, review2]
    );
    assert_eq!(first_notices.records[0].receipt_order, attention2);
    assert_eq!(first_sessions.records[0].session.key, codex);
    // A new P1 must be excluded by the receipt ceiling even when crossing to P2.
    storage
        .transaction(|tx| write(tx, &claude, "history", day(20), QUESTION, Some(P1)))
        .unwrap();
    let rest_events = storage
        .event_history(&event_query, first_events.next, Some(2))
        .unwrap();
    assert_eq!(
        rest_events
            .records
            .iter()
            .map(|e| e.receipt_order)
            .collect::<Vec<_>>(),
        [attention1, review1]
    );
    assert!(rest_events.next.is_none());
    let rest_notices = storage
        .notification_history(&notification_query, first_notices.next, Some(10))
        .unwrap();
    assert_eq!(
        rest_notices
            .records
            .iter()
            .map(|n| n.receipt_order)
            .collect::<Vec<_>>(),
        [attention1, review2, review1]
    );
    assert!(rest_notices.next.is_none());
    let rest_sessions = storage
        .session_history(&HistoryFilter::default(), first_sessions.next, Some(1))
        .unwrap();
    assert_eq!(rest_sessions.records[0].session.key, claude);

    let history = HistoryFilter {
        provider: Some(Provider::Claude),
        workspace: Some(WorkspaceId::new("history").unwrap()),
        since: Some(day(20)),
        until: Some(day(21)),
    };
    let filtered = storage
        .notification_history(
            &NotificationHistoryFilter {
                history: history.clone(),
                kind: Some(P1_PERMISSION),
                priority: Some(NotificationPriority::P1),
                read: ReadFilter::Read,
                dismissal: DismissalFilter::Active,
            },
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        filtered
            .records
            .iter()
            .map(|n| n.receipt_order)
            .collect::<Vec<_>>(),
        [attention2]
    );
    let filtered = storage
        .event_history(
            &EventHistoryFilter {
                history: history.clone(),
                kind: Some(EventKind::Stop),
            },
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        filtered
            .records
            .iter()
            .map(|e| e.receipt_order)
            .collect::<Vec<_>>(),
        [review1]
    );
    let filtered = storage
        .notification_history(
            &NotificationHistoryFilter {
                history,
                read: ReadFilter::Unread,
                dismissal: DismissalFilter::Dismissed,
                ..Default::default()
            },
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        filtered
            .records
            .iter()
            .map(|n| n.receipt_order)
            .collect::<Vec<_>>(),
        [review1]
    );
}

#[test]
fn history_default_limit_and_cursor_survive_deleted_rows() {
    let (_temp, path, mut storage) = setup();
    let key = key(Provider::Claude, "many");
    storage
        .transaction(|tx| {
            for _ in 0..55 {
                write(tx, &key, "a", day(20), NORMAL, None)?;
            }
            Ok(())
        })
        .unwrap();
    let filter = EventHistoryFilter::default();
    let first = storage.event_history(&filter, None, None).unwrap();
    assert_eq!(first.records.len(), 50);
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    raw.execute(
        "DELETE FROM session_events WHERE receipt_order IN (4, 6)",
        [],
    )
    .unwrap();
    drop(raw);
    let second = storage.event_history(&filter, first.next, None).unwrap();
    assert_eq!(
        second
            .records
            .iter()
            .map(|e| e.receipt_order)
            .collect::<Vec<_>>(),
        [5, 3, 2, 1]
    );
    assert!(second.next.is_none());
    assert_eq!(
        storage.event_history(&filter, None, Some(201)),
        Err(StorageError::InvalidInput("history page limit"))
    );
}

#[test]
fn idle_checkpoint_incremental_vacuum_and_size_are_observable_and_bounded() {
    let (_tmp, path, mut storage) = setup();
    let raw = rusqlite::Connection::open(path.join("klauvie.db")).unwrap();
    raw.execute_batch(
        "CREATE TABLE fixture_blob(contents BLOB);
        INSERT INTO fixture_blob VALUES (zeroblob(800000));
        DROP TABLE fixture_blob;",
    )
    .unwrap();
    drop(raw);
    let before = storage.storage_size().unwrap();
    let checkpoint = storage.checkpoint().unwrap();
    assert!(!checkpoint.busy);
    assert_eq!(checkpoint.wal_frames, checkpoint.checkpointed_frames);
    let step = storage.incremental_vacuum(3).unwrap();
    assert_eq!(step.free_pages_before - step.free_pages_after, 3);
    assert!(before.database_bytes > 0);
    assert!(matches!(
        storage.incremental_vacuum(65),
        Err(StorageError::InvalidInput("vacuum pages"))
    ));
}
