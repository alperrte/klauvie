use std::{
    fs,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use klauvie_domain::{OnboardingStatus, Provider, SessionId, SessionKey};
use rusqlite::ErrorCode;

use super::*;
use crate::{NotificationView, RetentionDays, Storage};

const BASE: &str = "
    INSERT INTO sessions(provider, provider_session_id, workspace_id, state, attention, lifecycle, last_seen_utc)
    VALUES (1, 'shared-fixture', 'workspace-fixture', 2, 1, 0, 10001),
           (2, 'shared-fixture', 'workspace-fixture', 3, NULL, 0, 10001);
    INSERT INTO session_events(provider, provider_session_id, kind, attention, evidence, received_utc,
      trusted_provider_event_id, trusted_sequence)
    VALUES (1, 'shared-fixture', 3, 1, 1, 10001, 'stable-fixture-id', 19),
           (2, 'shared-fixture', 1, NULL, 1, 10001, 'stable-fixture-id', 8),
           (1, 'shared-fixture', 0, NULL, 1, 10001, 'earlier-sequence', 5);";
const PENDING: &str = "
    INSERT INTO notifications VALUES (1, 1, 'shared-fixture', 1, 1, 10001, 12001, NULL);
    INSERT INTO notifications VALUES (2, 2, 'shared-fixture', 2, 0, 10001, NULL, 13001);
    UPDATE settings SET retention_days = 30;";
const CRASH_EVENT: &str = "
    INSERT INTO sessions(provider, provider_session_id, state, lifecycle, last_seen_utc)
      VALUES (1, 'abrupt-exit-fixture', 3, 0, 14001);
    INSERT INTO session_events(provider, provider_session_id, kind, evidence, received_utc,
      trusted_provider_event_id, trusted_sequence)
      VALUES (1, 'abrupt-exit-fixture', 1, 1, 14001, 'crash-event', 21);
    INSERT INTO session_sequence_watermarks VALUES (1, 'abrupt-exit-fixture', 21);
    INSERT INTO notifications VALUES (last_insert_rowid(), 1, 'abrupt-exit-fixture', 2, 0, 14001, NULL, NULL);";

fn fixture(version: usize) -> (tempfile::TempDir, PathBuf, Connection) {
    let root = tempfile::tempdir().unwrap();
    let directory = privacy::directory(&root.path().join("private")).unwrap();
    let path = directory.join(db::FILENAME);
    privacy::prepare_database(&path).unwrap();
    let mut connection = db::connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    migrate(&mut connection, &path, &MIGRATIONS[..version]).unwrap();
    (root, path, connection)
}

fn key(provider: Provider, id: &str) -> SessionKey {
    SessionKey {
        provider,
        session_id: SessionId::new(id).unwrap(),
    }
}

fn count(connection: &Connection, table: &str) -> i64 {
    connection
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
}

fn zero_foreign_key_errors(connection: &Connection) {
    assert_eq!(count(connection, "pragma_foreign_key_check"), 0);
}

fn open_copy(path: &Path) -> Connection {
    let copies: Vec<_> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|item| item.unwrap().path())
        .filter(|path| {
            path.extension().is_some_and(|extension| extension == "db")
                && path
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("pre-migration-")
        })
        .collect();
    assert_eq!(copies.len(), 1);
    db::connect(&copies[0], OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

#[test]
fn v1_wal_upgrade_to_latest_preserves_rows_links_and_atomic_backup() {
    let (_root, path, old) = fixture(1);
    old.execute_batch(BASE).unwrap();
    old.pragma_update(None, "journal_mode", "WAL").unwrap();
    old.execute_batch("PRAGMA wal_autocheckpoint=0; BEGIN IMMEDIATE;")
        .unwrap();
    old.execute_batch(PENDING).unwrap();
    old.execute_batch("COMMIT;").unwrap();
    assert!(fs::metadata(privacy::sidecar(&path, "-wal")).unwrap().len() > 32);

    let directory = path.parent().unwrap();
    let mut store = Storage::open(directory).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    assert_eq!(store.retention_days().unwrap(), RetentionDays::Thirty);
    let history = store
        .notifications_after(NotificationView::History, None, 10)
        .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].session, key(Provider::Claude, "shared-fixture"));
    assert_eq!(history[1].session, key(Provider::Codex, "shared-fixture"));
    assert_eq!(
        history[0].read_at,
        Some(std::time::UNIX_EPOCH + Duration::from_micros(12001))
    );
    assert_eq!(
        history[1].dismissed_at,
        Some(std::time::UNIX_EPOCH + Duration::from_micros(13001))
    );
    let events = store.events_after(None, None, 10).unwrap();
    assert_eq!(
        events
            .iter()
            .map(|row| row.receipt_order)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(
        events[0].trusted_provider_event_id,
        events[1].trusted_provider_event_id
    );
    assert_eq!(
        events[0]
            .trusted_provider_event_id
            .as_ref()
            .unwrap()
            .as_str(),
        "stable-fixture-id"
    );
    store
        .transaction(|tx| {
            for (provider, watermark) in [(Provider::Claude, 19), (Provider::Codex, 8)] {
                let checkpoint = tx
                    .session_checkpoint(&key(provider, "shared-fixture"))?
                    .unwrap();
                assert_eq!(checkpoint.latest_trusted_sequence(), Some(watermark));
                assert_eq!(
                    checkpoint
                        .snapshot()
                        .metadata
                        .workspace
                        .as_ref()
                        .unwrap()
                        .as_str(),
                    "workspace-fixture"
                );
            }
            Ok(())
        })
        .unwrap();
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 1);
    zero_foreign_key_errors(&backup);
    for (table, expected) in [("sessions", 2), ("session_events", 3), ("notifications", 2)] {
        assert_eq!(count(&backup, table), expected);
    }
    assert_eq!(
        crate::settings::read(&backup).unwrap(),
        RetentionDays::Thirty
    );
    let reads: (i64, i64) = backup
        .query_row(
            "SELECT a.read_at_utc, b.dismissed_at_utc FROM notifications a, notifications b
         WHERE a.receipt_order = 1 AND b.receipt_order = 2",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(reads, (12001, 13001));
    drop((store, backup, old));
    let reopened = Storage::open(directory).unwrap();
    assert_eq!(
        count(&reopened.connection, "schema_migrations"),
        SCHEMA_VERSION
    );
    assert_eq!(reopened.quarantined_recovery_count().unwrap(), 1);
}

#[test]
fn v2_to_v3_rolls_back_after_full_and_read_only_errors() {
    let (_root, path, mut old) = fixture(2);
    old.pragma_update(None, "journal_mode", "WAL").unwrap();
    let pages: i64 = old
        .pragma_query_value(None, "page_count", |row| row.get(0))
        .unwrap();
    old.pragma_update(None, "max_page_count", pages).unwrap();
    let mut test_migrations = MIGRATIONS.to_vec();
    test_migrations[2].sql = "UPDATE settings SET retention_days = 30;
        CREATE TABLE synthetic_extra(value BLOB);
        INSERT INTO synthetic_extra VALUES(zeroblob(1048576));";
    assert_eq!(
        migrate(&mut old, &path, &test_migrations),
        Err(StorageError::Migration {
            version: 3,
            cause: Box::new(StorageError::Database(ErrorCode::DiskFull))
        })
    );
    assert_eq!(validate(&old, MIGRATIONS).unwrap(), 2);
    assert_eq!(crate::settings::read(&old).unwrap(), RetentionDays::Seven);
    assert_eq!(validate(&open_copy(&path), MIGRATIONS).unwrap(), 2);
    drop(old);
    let mut read_only = db::connect(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert!(matches!(migrate(&mut read_only, &path, MIGRATIONS),
        Err(StorageError::Migration { version: 3, cause }) if *cause == StorageError::Database(ErrorCode::ReadOnly)));
    drop(read_only);
    let storage = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&storage.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    assert_eq!(storage.retention_days().unwrap(), RetentionDays::Seven);
}

#[test]
fn unsupported_or_damaged_latest_schema_is_left_intact() {
    let future = format!("PRAGMA user_version = {};", SCHEMA_VERSION + 1);
    for sql in [
        future.as_str(),
        "DELETE FROM schema_migrations WHERE version = 2;",
        "PRAGMA application_id = 1;",
        "DROP INDEX events_history_provider;",
        "DROP TABLE panel_trust;",
        "DROP TABLE session_attention_turns;",
        "DROP TABLE notification_question_options;",
        "DROP TABLE session_agents;",
        "DROP TABLE session_labels;",
        "DROP TABLE usage_notices;",
        "DROP TABLE session_titles;",
        "DROP TABLE usage_sources;",
        "DROP TABLE session_tasks;",
    ] {
        let (_root, path, old) = fixture(MIGRATIONS.len());
        old.execute_batch(sql).unwrap();
        drop(old);
        let before = fs::read(&path).unwrap();
        let result = Storage::open(path.parent().unwrap());
        if sql.contains("user_version") {
            assert!(
                matches!(result, Err(StorageError::UnsupportedSchema(v)) if v == SCHEMA_VERSION + 1)
            );
        } else {
            assert!(matches!(result, Err(StorageError::InvalidSchema)));
        }
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn v3_upgrade_adds_empty_panel_trust_and_keeps_a_v3_backup() {
    let (_root, path, old) = fixture(3);
    old.execute_batch(BASE).unwrap();
    old.execute_batch(PENDING).unwrap();
    drop(old);
    let directory = path.parent().unwrap();
    let store = Storage::open(directory).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    assert!(store.panel_trust().unwrap().is_empty());
    for (table, expected) in [("sessions", 2), ("session_events", 3), ("notifications", 2)] {
        assert_eq!(count(&store.connection, table), expected);
    }
    assert_eq!(store.retention_days().unwrap(), RetentionDays::Thirty);
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 3);
    for (table, expected) in [("sessions", 2), ("session_events", 3), ("notifications", 2)] {
        assert_eq!(count(&backup, table), expected);
    }
    assert!(backup.prepare("SELECT 1 FROM panel_trust").is_err());
}

#[test]
fn failed_v4_upgrade_rolls_back_to_v3() {
    let (_root, path, mut old) = fixture(3);
    old.execute_batch(BASE).unwrap();
    let mut test_migrations = MIGRATIONS.to_vec();
    test_migrations[3].sql =
        "CREATE TABLE panel_trust (provider INTEGER) STRICT; INVALID STATEMENT;";
    assert!(matches!(
        migrate(&mut old, &path, &test_migrations),
        Err(StorageError::Migration { version: 4, .. })
    ));
    assert_eq!(validate(&old, MIGRATIONS).unwrap(), 3);
    assert_eq!(count(&old, "sessions"), 2);
    assert!(old.prepare("SELECT 1 FROM panel_trust").is_err());
    assert_eq!(validate(&open_copy(&path), MIGRATIONS).unwrap(), 3);
    drop(old);
    let storage = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&storage.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    assert_eq!(count(&storage.connection, "sessions"), 2);
}

#[test]
fn v4_to_v5_upgrade_keeps_data_and_adds_an_empty_attention_turn_table() {
    let (_root, path, old) = fixture(4);
    old.execute_batch(BASE).unwrap();
    old.execute_batch(PENDING).unwrap();
    drop(old);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    assert_eq!(count(&store.connection, "session_attention_turns"), 0);
    for (table, expected) in [("sessions", 2), ("session_events", 3), ("notifications", 2)] {
        assert_eq!(count(&store.connection, table), expected);
    }
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 4);
    assert_eq!(count(&backup, "sessions"), 2);
    assert!(
        backup
            .prepare("SELECT 1 FROM session_attention_turns")
            .is_err()
    );
}

#[test]
fn deleting_a_session_removes_its_attention_turn() {
    let (_root, _path, connection) = fixture(5);
    connection.execute_batch(BASE).unwrap();
    connection
        .execute_batch(
            "INSERT INTO session_attention_turns VALUES (1, 'shared-fixture', 'turn-a');",
        )
        .unwrap();
    assert_eq!(count(&connection, "session_attention_turns"), 1);
    connection
        .execute(
            "DELETE FROM sessions WHERE provider = 1 AND provider_session_id = 'shared-fixture'",
            [],
        )
        .unwrap();
    assert_eq!(count(&connection, "session_attention_turns"), 0);
    assert!(
        connection
            .execute(
                "INSERT INTO session_attention_turns VALUES (1, 'missing', 'turn-a')",
                []
            )
            .is_err()
    );
}

#[test]
fn v5_to_v6_upgrade_keeps_data_and_adds_empty_content_tables() {
    let (_root, path, old) = fixture(5);
    old.execute_batch(BASE).unwrap();
    old.execute_batch(PENDING).unwrap();
    drop(old);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    for table in [
        "notification_content",
        "notification_questions",
        "notification_question_options",
    ] {
        assert_eq!(count(&store.connection, table), 0);
    }
    for (table, expected) in [("sessions", 2), ("session_events", 3), ("notifications", 2)] {
        assert_eq!(count(&store.connection, table), expected);
    }
    // Notifications from before the upgrade have no content and keep their generic text.
    let history = store
        .notifications_after(NotificationView::History, None, 10)
        .unwrap();
    assert!(history.iter().all(|record| record.content.is_none()));
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 5);
    assert!(
        backup
            .prepare("SELECT 1 FROM notification_content")
            .is_err()
    );
}

#[test]
fn notification_content_is_bounded_and_deleted_with_its_event() {
    let (_root, _path, connection) = fixture(6);
    connection.execute_batch(BASE).unwrap();
    connection.execute_batch(PENDING).unwrap();
    connection
        .execute_batch(
            "INSERT INTO notification_content (receipt_order, format, truncated) VALUES (1, 1, 0);
             INSERT INTO notification_questions VALUES (1, 0, 'Storage', 'Which storage?', 0);
             INSERT INTO notification_question_options VALUES (1, 0, 0, 'SQLite', 'One file');",
        )
        .unwrap();
    for invalid in [
        format!(
            "UPDATE notification_questions SET text = '{}'",
            "x".repeat(401)
        ),
        "UPDATE notification_questions SET text = ''".to_owned(),
        "UPDATE notification_questions SET position = 4".to_owned(),
        "INSERT INTO notification_question_options VALUES (1, 1, 0, 'Orphan', NULL)".to_owned(),
        "INSERT INTO notification_question_options VALUES (1, 0, 4, 'Fifth', NULL)".to_owned(),
        "UPDATE notification_content SET target = 'x'".to_owned(),
        "UPDATE notification_content SET format = 2".to_owned(),
        "INSERT INTO notification_content (receipt_order, format, truncated) VALUES (9, 1, 0)"
            .to_owned(),
    ] {
        assert!(connection.execute(&invalid, []).is_err(), "{invalid}");
    }
    connection
        .execute("DELETE FROM session_events WHERE receipt_order = 1", [])
        .unwrap();
    for table in [
        "notification_content",
        "notification_questions",
        "notification_question_options",
    ] {
        assert_eq!(count(&connection, table), 0, "{table}");
    }
    zero_foreign_key_errors(&connection);
}

fn child(path: &Path, operation: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("migrations::regressions::fixture_child")
        .arg("--ignored")
        .env("KLAUVIE_REGRESSION_DB", path)
        .env("KLAUVIE_REGRESSION_OPERATION", operation)
        .stdin(Stdio::null())
        .spawn()
        .unwrap()
}

fn child_status(mut child: Child) -> i32 {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code().unwrap();
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("fixture child exceeded time limit");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "launched by the isolated subprocess regression tests"]
fn fixture_child() {
    let path = PathBuf::from(std::env::var_os("KLAUVIE_REGRESSION_DB").unwrap());
    let operation = std::env::var("KLAUVIE_REGRESSION_OPERATION").unwrap();
    let directory = path.parent().unwrap();
    match operation.as_str() {
        "upgrade" => {
            let start = Instant::now();
            while !directory.join("synthetic-start").exists() {
                assert!(start.elapsed() < Duration::from_secs(10));
                thread::sleep(Duration::from_millis(5));
            }
            for _ in 0..10 {
                match Storage::open(directory) {
                    Ok(storage) => {
                        assert_eq!(
                            validate(&storage.connection, MIGRATIONS).unwrap(),
                            SCHEMA_VERSION
                        );
                        return;
                    }
                    Err(StorageError::Busy) => thread::sleep(Duration::from_millis(10)),
                    Err(error) => panic!("{error}"),
                }
            }
            panic!("migration did not release the write lock");
        }
        "exit-before-commit" | "exit-after-commit" => {
            let storage = Storage::open(directory).unwrap();
            storage
                .connection
                .execute_batch("BEGIN IMMEDIATE;")
                .unwrap();
            storage.connection.execute_batch(CRASH_EVENT).unwrap();
            if operation == "exit-after-commit" {
                storage.connection.execute_batch("COMMIT;").unwrap();
            }
            // Real process exit with no Rust destructors, registry update or ACK.
            std::process::exit(73);
        }
        _ => panic!("invalid fixture operation"),
    }
}

#[test]
fn two_processes_migrate_one_v2_database_only_once() {
    let (_root, path, old) = fixture(2);
    drop(old);
    let first = child(&path, "upgrade");
    let second = child(&path, "upgrade");
    fs::write(path.parent().unwrap().join("synthetic-start"), []).unwrap();
    let statuses = [child_status(first), child_status(second)];
    assert_eq!(statuses, [0, 0]);
    assert_eq!(validate(&open_copy(&path), MIGRATIONS).unwrap(), 2);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        count(&store.connection, "schema_migrations"),
        SCHEMA_VERSION
    );
    zero_foreign_key_errors(&store.connection);
}

#[test]
fn abrupt_exit_rolls_back_before_commit_and_recovers_all_artifacts_after_commit() {
    let (_root, path, old) = fixture(3);
    drop(old);
    for (operation, expected) in [("exit-before-commit", 0), ("exit-after-commit", 1)] {
        assert_eq!(child_status(child(&path, operation)), 73);
        let store = Storage::open(path.parent().unwrap()).unwrap();
        for table in [
            "sessions",
            "session_events",
            "session_sequence_watermarks",
            "notifications",
        ] {
            assert_eq!(count(&store.connection, table), expected);
        }
        zero_foreign_key_errors(&store.connection);
    }
}

#[test]
fn v6_to_v7_upgrade_keeps_data_and_adds_an_empty_agent_table() {
    let (_root, path, old) = fixture(6);
    old.execute_batch(BASE).unwrap();
    old.execute_batch(PENDING).unwrap();
    drop(old);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    assert_eq!(count(&store.connection, "session_agents"), 0);
    for (table, expected) in [("sessions", 2), ("session_events", 3), ("notifications", 2)] {
        assert_eq!(count(&store.connection, table), expected);
    }
    // Sessions saved before the upgrade have no running agents.
    let saved = store
        .last_known_session(&key(Provider::Claude, "shared-fixture"))
        .unwrap()
        .unwrap();
    assert!(saved.session.agents.is_empty());
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 6);
    assert!(backup.prepare("SELECT 1 FROM session_agents").is_err());
}

#[test]
fn session_agents_are_bounded_and_deleted_with_their_session() {
    let (_root, _path, connection) = fixture(7);
    connection.execute_batch(BASE).unwrap();
    connection
        .execute_batch(
            "INSERT INTO session_agents VALUES (1, 'shared-fixture', 0, 'a1', 1, 'Explore');",
        )
        .unwrap();
    for invalid in [
        "INSERT INTO session_agents VALUES (1, 'shared-fixture', 8, 'a2', 1, NULL)".to_owned(),
        "INSERT INTO session_agents VALUES (1, 'shared-fixture', 1, 'a1', 1, NULL)".to_owned(),
        "INSERT INTO session_agents VALUES (1, 'shared-fixture', 1, 'a3', 5, NULL)".to_owned(),
        format!(
            "INSERT INTO session_agents VALUES (1, 'shared-fixture', 1, '{}', 1, NULL)",
            "x".repeat(129)
        ),
        "INSERT INTO session_agents VALUES (1, 'missing', 0, 'a1', 1, NULL)".to_owned(),
    ] {
        assert!(connection.execute(&invalid, []).is_err(), "{invalid}");
    }
    connection
        .execute(
            "DELETE FROM sessions WHERE provider = 1 AND provider_session_id = 'shared-fixture'",
            [],
        )
        .unwrap();
    assert_eq!(count(&connection, "session_agents"), 0);
}

#[test]
fn v7_to_v8_upgrade_numbers_existing_sessions_per_project_in_first_seen_order() {
    let (_root, path, old) = fixture(7);
    old.execute_batch(BASE).unwrap();
    old.execute_batch(
        r"INSERT INTO sessions(provider, provider_session_id, workspace_id, state, lifecycle, last_seen_utc)
          VALUES (1, 'app-first', 'C:/Work/App/', 1, 0, 10002),
                 (2, 'app-second', 'c:\work\app', 1, 0, 10003),
                 (1, 'namesake', 'D:\Clients\App', 1, 0, 10004),
                 (1, 'nowhere', NULL, 0, 0, 10005);",
    )
    .unwrap();
    drop(old);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    let label = |provider, id: &str| {
        store
            .last_known_session(&key(provider, id))
            .unwrap()
            .unwrap()
            .label
    };
    assert_eq!(label(Provider::Claude, "shared-fixture").ordinal, Some(1));
    assert_eq!(label(Provider::Codex, "shared-fixture").ordinal, Some(2));
    // One folder written two ways is one project; a folder with the same last name is another.
    assert_eq!(label(Provider::Claude, "app-first").ordinal, Some(1));
    assert_eq!(label(Provider::Codex, "app-second").ordinal, Some(2));
    assert_eq!(label(Provider::Claude, "namesake").ordinal, Some(1));
    assert_eq!(label(Provider::Claude, "nowhere").ordinal, Some(1));
    assert!(label(Provider::Claude, "app-first").name.is_none());
    // The SQL backfill and the Rust key agree, so a later save does not renumber anything.
    let stored: String = store
        .connection
        .query_row(
            "SELECT project_key FROM session_labels WHERE provider_session_id = 'app-first'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let workspace = klauvie_domain::WorkspaceId::new("C:/Work/App/").unwrap();
    assert_eq!(stored, klauvie_domain::project_key(&workspace));
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 7);
    assert!(backup.prepare("SELECT 1 FROM session_labels").is_err());
}

#[test]
fn session_labels_are_bounded_and_deleted_with_their_session() {
    let (_root, _path, connection) = fixture(8);
    connection.execute_batch(BASE).unwrap();
    connection
        .execute_batch(
            "INSERT INTO session_labels VALUES (1, 'shared-fixture', 'k', 1, 'Refactor', NULL);",
        )
        .unwrap();
    for invalid in [
        "INSERT INTO session_labels VALUES (2, 'shared-fixture', 'k', 0, NULL, NULL)".to_owned(),
        "INSERT INTO session_labels VALUES (1, 'shared-fixture', 'k', 2, NULL, NULL)".to_owned(),
        "INSERT INTO session_labels VALUES (2, 'shared-fixture', 'k', 2, '', NULL)".to_owned(),
        format!(
            "INSERT INTO session_labels VALUES (2, 'shared-fixture', 'k', 2, '{}', NULL)",
            "ş".repeat(65)
        ),
        "INSERT INTO session_labels VALUES (1, 'missing', 'k', 1, NULL, NULL)".to_owned(),
    ] {
        assert!(connection.execute(&invalid, []).is_err(), "{invalid}");
    }
    connection
        .execute(
            "DELETE FROM sessions WHERE provider = 1 AND provider_session_id = 'shared-fixture'",
            [],
        )
        .unwrap();
    assert_eq!(count(&connection, "session_labels"), 0);
}

#[test]
fn v8_to_v9_upgrade_adds_limits_and_titles_without_touching_sessions() {
    let (_root, path, old) = fixture(8);
    old.execute_batch(BASE).unwrap();
    old.execute_batch(
        "INSERT INTO session_labels VALUES (1, 'shared-fixture', 'k', 1, 'Refactor', NULL);",
    )
    .unwrap();
    drop(old);
    let mut store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    assert!(store.usage().unwrap().is_empty(), "no invented values");
    assert!(store.usage_notices_enabled().unwrap());
    let session = key(Provider::Claude, "shared-fixture");
    let title = klauvie_domain::SessionTitle::new("Fix the login").unwrap();
    let set = |store: &mut Storage, key: &klauvie_domain::SessionKey, title| {
        store
            .transaction(|tx| tx.set_session_title(key, title))
            .unwrap()
    };
    assert!(set(&mut store, &session, Some(&title)));
    assert!(!set(&mut store, &session, Some(&title)), "nothing changed");
    assert!(!set(
        &mut store,
        &key(Provider::Claude, "missing"),
        Some(&title)
    ));
    let label = store.last_known_session(&session).unwrap().unwrap().label;
    assert_eq!(label.name.unwrap().as_str(), "Refactor");
    assert_eq!(label.title.as_ref(), Some(&title));
    assert!(set(&mut store, &session, None));
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 8);
    assert!(backup.prepare("SELECT 1 FROM usage_windows").is_err());
}

#[test]
fn v9_to_v10_upgrade_removes_only_sessions_that_never_did_anything() {
    let (_root, path, old) = fixture(9);
    old.execute_batch(BASE).unwrap();
    // One row per session: its only stored event is an end, unless noted otherwise.
    for (id, state, changed) in [
        ("ghost", 0, "NULL"),
        ("finished", 3, "10002"), // Its earlier events were removed by retention.
        ("stopped", 0, "10002"),  // Was working when it ended.
        ("named", 0, "NULL"),
        ("titled", 0, "NULL"),
        ("sequenced", 0, "NULL"),
        ("used", 0, "NULL"),
    ] {
        old.execute_batch(&format!(
            "INSERT INTO sessions(provider, provider_session_id, state, lifecycle, last_seen_utc, state_changed_utc)
             VALUES (1, '{id}', {state}, 0, 10005, {changed});
             INSERT INTO session_events(provider, provider_session_id, kind, evidence, received_utc)
             VALUES (1, '{id}', 5, 0, 10005);
             INSERT INTO session_labels VALUES (1, '{id}', 'k', 1, NULL, NULL);"
        ))
        .unwrap();
    }
    old.execute_batch(
        "INSERT INTO session_events(provider, provider_session_id, kind, evidence, received_utc)
         VALUES (1, 'used', 1, 0, 10004);
         INSERT INTO session_sequence_watermarks VALUES (1, 'sequenced', 7);
         INSERT INTO session_titles VALUES (1, 'titled', 'Fix the login');
         UPDATE session_labels SET name = 'Mine' WHERE provider_session_id = 'named';
         INSERT INTO sessions(provider, provider_session_id, state, lifecycle, last_seen_utc)
         VALUES (1, 'no-events-left', 0, 0, 10005);",
    )
    .unwrap();
    let before = count(&old, "sessions");
    let events = count(&old, "session_events");
    drop(old);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    let gone = store
        .last_known_session(&key(Provider::Claude, "ghost"))
        .unwrap();
    assert!(gone.is_none());
    assert_eq!(count(&store.connection, "sessions"), before - 1);
    assert_eq!(count(&store.connection, "session_events"), events - 1);
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 9);
    assert_eq!(count(&backup, "sessions"), before);
}

#[test]
fn v11_to_v12_upgrade_keeps_every_session_and_marks_none_as_stopped() {
    let (_root, path, old) = fixture(11);
    old.execute_batch(BASE).unwrap();
    let before = count(&old, "sessions");
    drop(old);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    assert_eq!(count(&store.connection, "sessions"), before);
    assert_eq!(count(&store.connection, "session_stops"), 0);
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 11);
}

#[test]
fn limits_and_titles_are_bounded_by_the_schema() {
    let (_root, _path, connection) = fixture(9);
    connection.execute_batch(BASE).unwrap();
    let account = "a".repeat(64);
    connection
        .execute_batch(&format!(
            "INSERT INTO usage_accounts VALUES (1, '{account}', 1, 0);
             INSERT INTO usage_windows VALUES (1, '{account}', 300, 10000, NULL, 0);
             INSERT INTO usage_notices VALUES (1, 1, '{account}', 300, 90, NULL, 0);
             INSERT INTO session_titles VALUES (1, 'shared-fixture', 'Fix');"
        ))
        .unwrap();
    for invalid in [
        "INSERT INTO usage_accounts VALUES (1, 'someone@example.com', 2, 0)".to_owned(),
        format!("INSERT INTO usage_accounts VALUES (3, '{account}', 2, 0)"),
        format!("INSERT INTO usage_windows VALUES (1, '{account}', 0, 1, NULL, 0)"),
        format!("INSERT INTO usage_windows VALUES (1, '{account}', 60, 10001, NULL, 0)"),
        format!("INSERT INTO usage_windows VALUES (2, '{account}', 60, 1, NULL, 0)"),
        format!("INSERT INTO usage_notices VALUES (2, 1, '{account}', 300, 80, NULL, 0)"),
        "INSERT INTO usage_settings VALUES (2, 1)".to_owned(),
        "INSERT INTO session_titles VALUES (1, 'missing', 'x')".to_owned(),
        format!(
            "INSERT INTO session_titles VALUES (2, 'shared-fixture', '{}')",
            "x".repeat(65)
        ),
    ] {
        assert!(connection.execute(&invalid, []).is_err(), "{invalid}");
    }
    connection
        .execute_batch("DELETE FROM usage_accounts; DELETE FROM sessions WHERE provider = 1;")
        .unwrap();
    for table in ["usage_windows", "usage_notices", "session_titles"] {
        assert_eq!(count(&connection, table), 0, "{table}");
    }
}

#[test]
fn asking_the_claude_account_stays_off_until_the_user_turns_it_on() {
    let (_root, path, old) = fixture(10);
    drop(old);
    let mut store = Storage::open(path.parent().unwrap()).unwrap();
    assert!(!store.reads_claude_account().unwrap());
    store
        .transaction(|tx| tx.set_reads_claude_account(true))
        .unwrap();
    drop(store);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert!(store.reads_claude_account().unwrap());
    for invalid in [
        "INSERT INTO usage_sources VALUES (2, 0)",
        "UPDATE usage_sources SET claude_account = 2",
    ] {
        assert!(store.connection.execute(invalid, []).is_err(), "{invalid}");
    }
}

#[test]
fn v12_to_v13_upgrade_never_sends_an_existing_user_to_the_first_setup() {
    // An empty database of an older version is an existing installation too.
    let approval = format!(
        "INSERT INTO panel_trust VALUES (1, '{}', 1, 1, 1, 5, 0, 'C:/Users/Şule Işık/.claude');",
        "a".repeat(64)
    );
    for rows in [format!("{BASE}{approval}"), String::new()] {
        let (_root, path, old) = fixture(12);
        old.execute_batch(&rows).unwrap();
        let tables = [
            "sessions",
            "session_events",
            "notifications",
            "panel_trust",
            "session_labels",
            "usage_accounts",
        ];
        let before = tables.map(|table| count(&old, table));
        drop(old);
        let store = Storage::open(path.parent().unwrap()).unwrap();
        assert_eq!(
            validate(&store.connection, MIGRATIONS).unwrap(),
            SCHEMA_VERSION
        );
        let onboarding = store.onboarding().unwrap();
        assert_eq!(onboarding.status, OnboardingStatus::NotRequired);
        assert_eq!(
            (onboarding.started_at, onboarding.finished_at),
            (None, None)
        );
        assert_eq!(tables.map(|table| count(&store.connection, table)), before);
        zero_foreign_key_errors(&store.connection);
        let check: String = store
            .connection
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(check, "ok");
    }
}

#[test]
fn v13_to_v14_upgrade_keeps_data_and_adds_an_empty_task_table() {
    let (_root, path, old) = fixture(13);
    old.execute_batch(BASE).unwrap();
    old.execute_batch(PENDING).unwrap();
    drop(old);
    let store = Storage::open(path.parent().unwrap()).unwrap();
    assert_eq!(
        validate(&store.connection, MIGRATIONS).unwrap(),
        SCHEMA_VERSION
    );
    for (table, expected) in [
        ("session_tasks", 0),
        ("sessions", 2),
        ("session_events", 3),
        ("notifications", 2),
    ] {
        assert_eq!(count(&store.connection, table), expected);
    }
    zero_foreign_key_errors(&store.connection);
    let backup = open_copy(&path);
    assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 13);
    assert!(backup.prepare("SELECT 1 FROM session_tasks").is_err());
}

#[test]
fn session_tasks_are_bounded_and_deleted_with_their_session() {
    let (_root, _path, connection) = fixture(14);
    connection.execute_batch(BASE).unwrap();
    connection
        .execute_batch("INSERT INTO session_tasks VALUES (1, 'shared-fixture', 0, 'b1', 2, 10, 0);")
        .unwrap();
    let too_long = "x".repeat(129);
    for invalid in [
        "1, 'shared-fixture', 0, 'b2', 2, 10, 0",
        "1, 'shared-fixture', 16, 'b2', 2, 10, 0",
        "1, 'shared-fixture', 1, '', 2, 10, 0",
        &format!("1, 'shared-fixture', 1, '{too_long}', 2, 10, 0"),
        "1, 'shared-fixture', 1, 'b2', 4, 10, 0",
        "1, 'shared-fixture', 1, 'b2', 2, NULL, 0",
        "1, 'shared-fixture', 1, 'b2', 2, 10, 2",
        "1, 'missing', 0, 'b2', 2, 10, 0",
    ] {
        let insert = format!("INSERT INTO session_tasks VALUES ({invalid})");
        assert!(connection.execute(&insert, []).is_err(), "{invalid}");
    }
    connection
        .execute(
            "DELETE FROM sessions WHERE provider = 1 AND provider_session_id = 'shared-fixture'",
            [],
        )
        .unwrap();
    assert_eq!(count(&connection, "session_tasks"), 0);
}

#[test]
fn a_failed_v13_upgrade_leaves_version_12_as_it_was() {
    let (_root, path, mut old) = fixture(12);
    old.execute_batch(BASE).unwrap();
    let mut broken = MIGRATIONS.to_vec();
    let sql = format!("{V13}\nINVALID STATEMENT;");
    broken[12].sql = Box::leak(sql.into_boxed_str());
    assert!(matches!(
        migrate(&mut old, &path, &broken),
        Err(StorageError::Migration { version: 13, .. })
    ));
    assert_eq!(validate(&old, MIGRATIONS).unwrap(), 12);
    assert_eq!(count(&old, "sessions"), 2);
    assert!(old.prepare("SELECT 1 FROM onboarding").is_err());
}

/// The procedure in docs/STORAGE.md: with the app closed, the copy taken before the upgrade takes
/// the place of the database, and the build that knows only version 12 opens it again.
#[test]
fn the_copy_taken_before_v13_can_be_put_back_for_the_older_version() {
    let (_root, path, old) = fixture(12);
    old.execute_batch(BASE).unwrap();
    old.execute_batch(PENDING).unwrap();
    drop(old);
    drop(Storage::open(path.parent().unwrap()).unwrap());
    let mut newer = db::connect(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert!(matches!(
        inspect_version(&mut newer, &MIGRATIONS[..12]),
        Err(StorageError::UnsupportedSchema(SCHEMA_VERSION))
    ));
    drop(newer);

    let copy = PathBuf::from(open_copy(&path).path().unwrap());
    fs::rename(&path, path.with_extension("v13")).unwrap();
    for suffix in ["-wal", "-shm"] {
        let _ = fs::remove_file(privacy::sidecar(&path, suffix));
    }
    fs::copy(copy, &path).unwrap();
    privacy::check_files(&path).unwrap();
    let mut restored = db::connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    migrate(&mut restored, &path, &MIGRATIONS[..12]).unwrap();
    assert_eq!(count(&restored, "sessions"), 2);
    assert_eq!(count(&restored, "notifications"), 2);
}
