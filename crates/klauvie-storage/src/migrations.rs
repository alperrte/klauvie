use std::path::{Path, PathBuf};

use rusqlite::{
    Connection, OpenFlags, TransactionBehavior,
    backup::{Backup, StepResult},
};

use crate::{Result, StorageError, db, onboarding, privacy};

#[cfg(test)]
mod regressions;

const APPLICATION_ID: i64 = 0x4b4c4155; // KLAU
const V1: &str = include_str!("../migrations/001_initial.sql");
const V2: &str = include_str!("../migrations/002_session_watermarks.sql");
const V3: &str = include_str!("../migrations/003_history_indexes.sql");
const V4: &str = include_str!("../migrations/004_panel_trust.sql");
const V5: &str = include_str!("../migrations/005_session_attention_turns.sql");
const V6: &str = include_str!("../migrations/006_notification_content.sql");
const V7: &str = include_str!("../migrations/007_session_agents.sql");
const V8: &str = include_str!("../migrations/008_session_labels.sql");
const V9: &str = include_str!("../migrations/009_usage_limits.sql");
const V10: &str = include_str!("../migrations/010_ends_without_a_session.sql");
const V11: &str = include_str!("../migrations/011_claude_account_limits.sql");
/// The sessions whose main turn was interrupted. Their row in `sessions` says 0 (unknown): its CHECK
/// predates this state, and rebuilding that table would touch every table that refers to it.
/// (Kept here, not in the file: `verify_schema` compares statements that start with `CREATE`.)
const V12: &str = include_str!("../migrations/012_session_stops.sql");
/// Adds the first-setup progress as "not required": whoever has a database to upgrade already uses
/// Klauvie. `migrate` corrects the row when it creates the database itself.
const V13: &str = include_str!("../migrations/013_onboarding.sql");
/// The background work a session's last Stop reported (KL-018.1). Rows are only added by the next
/// Stop, so an upgraded database starts with none: nothing is known about work of earlier turns.
const V14: &str = include_str!("../migrations/014_session_tasks.sql");
const ONBOARDING_VERSION: i64 = 13;
const MIGRATIONS: &[Migration] = &[
    Migration {
        sql: V1,
        verify: verify_v1,
    },
    Migration {
        sql: V2,
        verify: verify_v2,
    },
    Migration {
        sql: V3,
        verify: verify_v3,
    },
    Migration {
        sql: V4,
        verify: verify_v4,
    },
    Migration {
        sql: V5,
        verify: verify_v5,
    },
    Migration {
        sql: V6,
        verify: verify_v6,
    },
    Migration {
        sql: V7,
        verify: verify_v7,
    },
    Migration {
        sql: V8,
        verify: verify_v8,
    },
    Migration {
        sql: V9,
        verify: verify_v9,
    },
    // Removes rows only, so the schema to verify is still the one of version 9.
    Migration {
        sql: V10,
        verify: verify_v9,
    },
    Migration {
        sql: V11,
        verify: verify_v11,
    },
    Migration {
        sql: V12,
        verify: verify_v12,
    },
    Migration {
        sql: V13,
        verify: verify_v13,
    },
    Migration {
        sql: V14,
        verify: verify_v14,
    },
];
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

#[derive(Clone, Copy)]
struct Migration {
    sql: &'static str,
    verify: fn(&Connection) -> Result<()>,
}

pub(crate) fn initialize(connection: &mut Connection, path: &Path) -> Result<()> {
    migrate(connection, path, MIGRATIONS)
}

pub(crate) fn preflight(connection: &mut Connection) -> Result<()> {
    inspect_version(connection, MIGRATIONS).map(|_| ())
}

fn inspect_version(connection: &mut Connection, migrations: &[Migration]) -> Result<i64> {
    let read = connection.transaction()?;
    let version = validate(&read, migrations)?;
    read.commit()?;
    Ok(version)
}

fn migrate(connection: &mut Connection, path: &Path, migrations: &[Migration]) -> Result<()> {
    let target = migrations.len() as i64;
    let initial = inspect_version(connection, migrations)?;
    if initial == target {
        return Ok(());
    }
    // SQLite only enables pointer-map creation before the first schema transaction.
    if initial == 0 {
        connection.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
    }
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = validate(&tx, migrations)?;
    if version > 0 && version < target {
        // This transaction excludes writers while a second connection backs up committed pages.
        let source = db::connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        backup(&source, path.parent().ok_or(StorageError::InsecurePath)?)?;
    }
    for (index, migration) in migrations.iter().enumerate().skip(version as usize) {
        let current = index as i64 + 1;
        apply(&tx, current, migration.sql)
            .and_then(|()| {
                if version == 0 && current == ONBOARDING_VERSION {
                    onboarding::mark_new_installation(&tx)?;
                }
                Ok(())
            })
            .and_then(|()| validate(&tx, migrations).map(|_| ()))
            .map_err(|cause| StorageError::Migration {
                version: current,
                cause: Box::new(cause),
            })?;
    }
    tx.commit()?;
    Ok(())
}

fn apply(connection: &Connection, version: i64, sql: &str) -> Result<()> {
    connection.execute_batch(sql)?;
    if version == 1 {
        connection.pragma_update(None, "application_id", APPLICATION_ID)?;
        connection.execute("INSERT INTO settings VALUES (1, 7)", [])?;
    }
    connection.execute("INSERT INTO schema_migrations VALUES (?1)", [version])?;
    connection.pragma_update(None, "user_version", version)?;
    Ok(())
}

fn validate(connection: &Connection, migrations: &[Migration]) -> Result<i64> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > migrations.len() as i64 {
        return Err(StorageError::UnsupportedSchema(version));
    }
    let id: i64 = connection.pragma_query_value(None, "application_id", |row| row.get(0))?;
    if version == 0 && id == 0 && catalog(connection)?.is_empty() {
        return Ok(0);
    }
    if version <= 0 || id != APPLICATION_ID {
        return Err(StorageError::InvalidSchema);
    }
    (migrations[version as usize - 1].verify)(connection)?;
    let mut ledger =
        connection.prepare("SELECT version FROM schema_migrations ORDER BY version")?;
    let versions = ledger
        .query_map([], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if versions.into_iter().ne(1..=version)
        || connection.pragma_query_value(None, "auto_vacuum", |row| row.get::<_, i64>(0))? != 2
    {
        return Err(StorageError::InvalidSchema);
    }
    Ok(version)
}

fn catalog(connection: &Connection) -> Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT sql FROM sqlite_schema
         WHERE name NOT GLOB 'sqlite_*' ORDER BY sql COLLATE BINARY",
    )?;
    Ok(statement
        .query_map([], |row| {
            row.get::<_, String>(0).map(|sql| sql.replace("\r\n", "\n"))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

fn verify_v1(connection: &Connection) -> Result<()> {
    verify_schema(connection, V1)
}

fn verify_v2(connection: &Connection) -> Result<()> {
    verify_schema(connection, &format!("{V1}\n{V2}"))
}

fn verify_v3(connection: &Connection) -> Result<()> {
    verify_schema(connection, &format!("{V1}\n{V2}\n{V3}"))
}

fn verify_v4(connection: &Connection) -> Result<()> {
    verify_schema(
        connection,
        &format!(
            "{V1}
{V2}
{V3}
{V4}"
        ),
    )
}

fn verify_v5(connection: &Connection) -> Result<()> {
    verify_schema(connection, &format!("{V1}\n{V2}\n{V3}\n{V4}\n{V5}"))
}

fn verify_v6(connection: &Connection) -> Result<()> {
    verify_schema(connection, &format!("{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}"))
}

fn verify_v7(connection: &Connection) -> Result<()> {
    verify_schema(
        connection,
        &format!("{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}\n{V7}"),
    )
}

fn verify_v8(connection: &Connection) -> Result<()> {
    verify_schema(
        connection,
        &format!("{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}\n{V7}\n{V8}"),
    )
}

fn verify_v9(connection: &Connection) -> Result<()> {
    verify_schema(
        connection,
        &format!("{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}\n{V7}\n{V8}\n{V9}"),
    )
}

fn verify_v11(connection: &Connection) -> Result<()> {
    verify_schema(
        connection,
        &format!("{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}\n{V7}\n{V8}\n{V9}\n{V11}"),
    )
}

fn verify_v12(connection: &Connection) -> Result<()> {
    verify_schema(
        connection,
        &format!("{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}\n{V7}\n{V8}\n{V9}\n{V11}\n{V12}"),
    )
}

fn verify_v13(connection: &Connection) -> Result<()> {
    verify_schema(
        connection,
        &format!("{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}\n{V7}\n{V8}\n{V9}\n{V11}\n{V12}\n{V13}"),
    )
}

fn verify_v14(connection: &Connection) -> Result<()> {
    verify_schema(
        connection,
        &format!(
            "{V1}\n{V2}\n{V3}\n{V4}\n{V5}\n{V6}\n{V7}\n{V8}\n{V9}\n{V11}\n{V12}\n{V13}\n{V14}"
        ),
    )
}

fn verify_schema(connection: &Connection, sql: &str) -> Result<()> {
    let sql = sql.replace("\r\n", "\n");
    let mut expected: Vec<_> = sql
        .split(';')
        .map(str::trim)
        .filter(|sql| sql.starts_with("CREATE "))
        .collect();
    expected.sort_unstable();
    if catalog(connection)? != expected {
        return Err(StorageError::InvalidSchema);
    }
    let settings: i64 = connection.query_row(
        "SELECT count(*) FROM settings WHERE id = 1 AND retention_days IN (7, 30)",
        [],
        |row| row.get(0),
    )?;
    if settings != 1 {
        return Err(StorageError::InvalidSchema);
    }
    Ok(())
}

fn backup(source: &Connection, directory: &Path) -> Result<PathBuf> {
    let output = tempfile::Builder::new()
        .prefix("pre-migration-")
        .suffix(".tmp")
        .tempfile_in(directory)?;
    privacy::verify(output.path(), false)?;
    {
        let mut dest = db::connect(output.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        {
            let backup = Backup::new(source, &mut dest)?;
            match backup.step(-1)? {
                StepResult::Done => {}
                _ => return Err(StorageError::Busy),
            }
        }
        let mode: String =
            dest.pragma_update_and_check(None, "journal_mode", "DELETE", |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("delete") {
            return Err(StorageError::Busy);
        }
        dest.close().map_err(|(_, error)| error)?;
    }
    privacy::check_files(output.path())?;
    output.as_file().sync_all()?;
    let path = output.path().with_extension("db");
    output
        .persist_noclobber(&path)
        .map_err(|error| error.error)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RetentionDays, Storage};

    #[test]
    fn failed_initial_migration_leaves_no_partial_schema() {
        let root = tempfile::tempdir().unwrap();
        let directory = privacy::directory(&root.path().join("private")).unwrap();
        let path = directory.join("klauvie.db");
        privacy::prepare_database(&path).unwrap();
        let mut connection = db::connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        let bad = "CREATE TABLE partial (id INTEGER PRIMARY KEY); INVALID STATEMENT;";
        assert!(matches!(
            migrate(
                &mut connection,
                &path,
                &[Migration {
                    sql: bad,
                    verify: verify_v1
                }]
            ),
            Err(StorageError::Migration { version: 1, .. })
        ));
        assert_eq!(validate(&connection, MIGRATIONS).unwrap(), 0);
        assert!(path.exists());
        assert_eq!(
            Storage::open(&directory).unwrap().retention_days().unwrap(),
            RetentionDays::Seven
        );
    }

    #[test]
    fn failed_upgrade_preserves_a_consistent_backup_including_wal_data() {
        let root = tempfile::tempdir().unwrap();
        let directory = privacy::directory(&root.path().join("private")).unwrap();
        let path = directory.join("klauvie.db");
        privacy::prepare_database(&path).unwrap();
        let mut connection = db::connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        migrate(&mut connection, &path, &MIGRATIONS[..1]).unwrap();
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .unwrap();
        connection
            .execute("UPDATE settings SET retention_days = 30", [])
            .unwrap();
        assert!(directory.join("klauvie.db-wal").exists());
        let v2 = "UPDATE settings SET retention_days = 7; CREATE TABLE test_v2 (id INTEGER); INVALID STATEMENT;";
        assert!(matches!(
            migrate(
                &mut connection,
                &path,
                &[
                    Migration {
                        sql: V1,
                        verify: verify_v1
                    },
                    Migration {
                        sql: v2,
                        verify: verify_v1
                    },
                ]
            ),
            Err(StorageError::Migration { version: 2, .. })
        ));
        assert_eq!(validate(&connection, MIGRATIONS).unwrap(), 1);
        assert_eq!(
            connection
                .query_row("SELECT retention_days FROM settings", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            30
        );

        let backups: Vec<_> = std::fs::read_dir(directory)
            .unwrap()
            .map(|item| item.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("pre-migration-")
            })
            .collect();
        assert_eq!(backups.len(), 1);
        let path = &backups[0];
        privacy::verify(path, false).unwrap();
        let backup = db::connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(validate(&backup, MIGRATIONS).unwrap(), 1);
        assert_eq!(
            backup
                .query_row("SELECT retention_days FROM settings", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            30
        );
    }

    #[test]
    fn connection_enforces_bound_and_durability_pragmas() {
        let root = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(root.path().join("private")).unwrap();
        let get = |pragma| {
            storage
                .connection
                .pragma_query_value(None, pragma, |row| row.get::<_, i64>(0))
                .unwrap()
        };
        assert_eq!(get("foreign_keys"), 1);
        assert_eq!(get("synchronous"), 2);
        assert_eq!(get("busy_timeout"), db::BUSY_TIMEOUT.as_millis() as i64);
        assert_eq!(get("trusted_schema"), 0);
        let mut second = Storage::open(root.path().join("private")).unwrap();
        storage
            .transaction(|_| {
                assert_eq!(second.transaction(|_| Ok(())), Err(StorageError::Busy));
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn watermark_is_seeded_from_the_highest_v1_sequence_per_session() {
        let root = tempfile::tempdir().unwrap();
        let directory = privacy::directory(&root.path().join("private")).unwrap();
        let path = directory.join("klauvie.db");
        privacy::prepare_database(&path).unwrap();
        let mut connection = db::connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        migrate(&mut connection, &path, &MIGRATIONS[..1]).unwrap();
        connection.execute_batch(
            "INSERT INTO sessions(provider, provider_session_id, state, lifecycle, last_seen_utc)
                 VALUES (1, 'shared-fixture', 0, 0, 0), (2, 'shared-fixture', 0, 0, 0);
             INSERT INTO session_events(provider, provider_session_id, kind, evidence, received_utc, trusted_sequence)
                 VALUES (1, 'shared-fixture', 0, 0, 0, 20), (1, 'shared-fixture', 0, 0, 0, 8),
                        (2, 'shared-fixture', 0, 0, 0, 5);"
        ).unwrap();
        drop(connection);

        let mut upgraded = Storage::open(directory).unwrap();
        upgraded
            .transaction(|tx| {
                use klauvie_domain::{Provider, SessionId, SessionKey};
                for (provider, expected) in [(Provider::Claude, 20), (Provider::Codex, 5)] {
                    let key = SessionKey {
                        provider,
                        session_id: SessionId::new("shared-fixture").unwrap(),
                    };
                    let machine = tx.session_checkpoint(&key)?.unwrap();
                    assert_eq!(machine.latest_trusted_sequence(), Some(expected));
                }
                Ok(())
            })
            .unwrap();
    }
}
