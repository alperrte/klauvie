use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rusqlite::{
    OpenFlags,
    backup::{Backup, StepResult},
};

use crate::{
    Result, RuntimeLease, Storage, StorageError, db, privacy,
    values::{from_utc, to_utc},
};

pub const DAILY_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const DAILY_MICROS: i64 = DAILY_INTERVAL.as_micros() as i64;
pub const ROUTINE_BACKUP_LIMIT: usize = 3;
const EXPIRY_MICROS: i64 = 3 * DAILY_MICROS;
const STEP_PAGES: i32 = 32;
const BACKUP_BUSY: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutineBackup {
    pub path: PathBuf,
    pub created_at: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupOutcome {
    Created(RoutineBackup),
    NotDue,
    Deferred,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DeleteConsent {
    #[default]
    Unconfirmed,
    Confirmed,
}

impl Storage {
    /// Migration copies contain unversioned deletion history. Expose only their count.
    pub fn quarantined_recovery_count(&self) -> Result<usize> {
        recovery_count(&self.directory)
    }

    /// All legacy migration copies lack proof of later user deletions. Never open or copy them.
    pub fn validate_legacy_recovery_restore() -> Result<()> {
        Err(StorageError::UnprovenRecovery)
    }

    pub fn routine_backups(&self) -> Result<Vec<RoutineBackup>> {
        let _guard = lifecycle_lock(&self.directory)?;
        routine_paths(&self.directory)?
            .into_iter()
            .map(|(at, path)| {
                Ok(RoutineBackup {
                    path,
                    created_at: from_utc(at)?,
                })
            })
            .collect()
    }

    /// Run when idle. Returning true from should_yield aborts unpublished staging between page steps.
    pub fn backup_if_due(
        &mut self,
        now: SystemTime,
        mut should_yield: impl FnMut() -> bool,
    ) -> Result<BackupOutcome> {
        let now_micros = to_utc(now)?;
        if now_micros < 0 {
            return Err(StorageError::InvalidInput("backup timestamp"));
        }
        if should_yield() {
            return Ok(BackupOutcome::Deferred);
        }
        let _guard = lifecycle_lock(&self.directory)?;
        remove_staging(&self.directory)?;
        let mut backups = Vec::new();
        for (at, path) in routine_paths(&self.directory)? {
            if at > now_micros || now_micros.saturating_sub(at) >= EXPIRY_MICROS {
                remove_set(&path)?;
            } else {
                backups.push((at, path));
            }
        }
        if crate::lifecycle::has_expired_data(&self.connection, now)? {
            return Ok(BackupOutcome::Deferred);
        }
        if backups
            .last()
            .is_some_and(|(at, _)| now_micros - at < DAILY_MICROS)
        {
            // A previous successful publication may have been interrupted before its rotation.
            rotate_routine(&backups)?;
            return Ok(BackupOutcome::NotDue);
        }

        let staging = tempfile::Builder::new()
            .prefix(".daily-stage-")
            .suffix(".tmp")
            .tempfile_in(&self.directory)?;
        privacy::verify(staging.path(), false)?;
        {
            let source = db::connect(
                &self.directory.join(db::FILENAME),
                OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?;
            source.busy_timeout(BACKUP_BUSY)?;
            let mut dest = db::connect(staging.path(), OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            dest.busy_timeout(BACKUP_BUSY)?;
            {
                let copy = Backup::new(&source, &mut dest)?;
                loop {
                    if should_yield() {
                        return Ok(BackupOutcome::Deferred);
                    }
                    match copy.step(STEP_PAGES)? {
                        StepResult::Done => break,
                        StepResult::More => {}
                        _ => return Err(StorageError::Busy),
                    }
                }
            }
            // Publish one self-contained file, independently of the source's WAL mode.
            let mode: String =
                dest.pragma_update_and_check(None, "journal_mode", "DELETE", |row| row.get(0))?;
            if !mode.eq_ignore_ascii_case("delete") {
                return Err(StorageError::Busy);
            }
            dest.close().map_err(|(_, error)| error)?;
        }
        if should_yield() {
            return Ok(BackupOutcome::Deferred);
        }
        staging.as_file().sync_all()?;
        let path = self.directory.join(format!("daily-{now_micros}.db"));
        staging
            .persist_noclobber(&path)
            .map_err(|error| error.error)?;
        privacy::verify(&path, false)?;
        #[cfg(unix)]
        fs::File::open(&self.directory)?.sync_all()?;
        backups.push((now_micros, path.clone()));
        rotate_routine(&backups)?;
        Ok(BackupOutcome::Created(RoutineBackup {
            path,
            created_at: from_utc(now_micros)?,
        }))
    }

    /// Requires a stopped app/runtime and closed external SQLite tools.
    /// All Storage handles in this or a cooperating process hold a shared access lock.
    pub fn delete_all_local_data(
        directory: impl AsRef<Path>,
        consent: DeleteConsent,
    ) -> Result<usize> {
        if consent != DeleteConsent::Confirmed {
            return Err(StorageError::ApprovalRequired);
        }
        let directory = privacy::existing_directory(directory.as_ref())?;
        let _exclusive = db::lock(&directory, db::ACCESS_LOCK, false, false)?;
        let _no_runtime = db::lock(&directory, db::INSTANCE_LOCK, true, true)?;
        delete_managed_files(&directory)
    }

    /// For the uninstaller: the same, and the empty directory goes too. A file Klauvie does not
    /// know keeps the directory and is an error.
    pub fn remove_data_directory(
        directory: impl AsRef<Path>,
        consent: DeleteConsent,
    ) -> Result<()> {
        let directory = directory.as_ref();
        Self::delete_all_local_data(directory, consent)?;
        let left = fs::read_dir(directory)?
            .map(|item| Ok(item?.path()))
            .collect::<Result<Vec<_>>>()?;
        let locks = [db::ACCESS_LOCK, db::LIFECYCLE_LOCK, db::INSTANCE_LOCK];
        // Locks stay with a file that stays, so another attempt finds what it expects.
        if !left
            .iter()
            .all(|path| locks.iter().any(|lock| path.ends_with(lock)))
        {
            return Err(std::io::Error::from(std::io::ErrorKind::DirectoryNotEmpty).into());
        }
        for path in left {
            fs::remove_file(path)?;
        }
        Ok(fs::remove_dir(directory)?)
    }
}

impl RuntimeLease {
    /// The owner must first shut down its runtime and reclaim the lease from all workers.
    pub fn delete_all_local_data(&mut self, consent: DeleteConsent) -> Result<usize> {
        if consent != DeleteConsent::Confirmed {
            return Err(StorageError::ApprovalRequired);
        }
        let directory = privacy::existing_directory(self.directory())?;
        let _exclusive = db::lock(&directory, db::ACCESS_LOCK, false, false)?;
        delete_managed_files(&directory)
    }
}

fn delete_managed_files(directory: &Path) -> Result<usize> {
    let mut backups = Vec::new();
    let mut main = Vec::new();
    for item in fs::read_dir(directory)? {
        let path = item?.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let base = strip_sidecar(name);
        if base == db::FILENAME {
            privacy::verify(&path, false)?;
            main.push(path);
        } else if routine_time(base).is_some()
            || recovery_name(base)
            || staging_name(base)
            || migration_staging_name(base)
        {
            privacy::verify(&path, false)?;
            backups.push(path);
        }
    }

    let database = directory.join(db::FILENAME);
    if main.contains(&database) {
        let connection = db::connect(&database, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.busy_timeout(Duration::ZERO)?;
        // Switching out of WAL demands that other active SQLite connections release it.
        let mode: String =
            connection.pragma_update_and_check(None, "journal_mode", "DELETE", |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("delete") {
            return Err(StorageError::Busy);
        }
        connection.close().map_err(|(_, error)| error)?;
    }

    let mut removed = 0;
    main.sort_unstable_by_key(|path| path == &database);
    // Backups go first so a partial failure cannot leave valid old copies after main deletion.
    for path in backups.into_iter().chain(main) {
        removed += usize::from(remove_verified(&path)?);
    }
    Ok(removed)
}

fn rotate_routine(backups: &[(i64, PathBuf)]) -> Result<()> {
    for (_, oldest) in backups
        .iter()
        .take(backups.len().saturating_sub(ROUTINE_BACKUP_LIMIT))
    {
        remove_set(oldest)?;
    }
    Ok(())
}

pub(crate) fn lifecycle_lock(directory: &Path) -> Result<db::LockedFile> {
    db::lock(directory, db::LIFECYCLE_LOCK, false, true)
}

/// Must hold the lifecycle lock. Delete before the caller commits a privacy-sensitive change.
pub(crate) fn purge_routine(directory: &Path) -> Result<()> {
    let removed = remove_matching(directory, |base| {
        routine_time(base).is_some() || staging_name(base)
    })?;
    #[cfg(unix)]
    if removed {
        fs::File::open(directory)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = removed;
    Ok(())
}

fn routine_paths(directory: &Path) -> Result<Vec<(i64, PathBuf)>> {
    let mut paths = Vec::new();
    for item in fs::read_dir(directory)? {
        let path = item?.path();
        if let Some(at) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(routine_time)
        {
            privacy::check_files(&path)?;
            paths.push((at, path));
        }
    }
    paths.sort_unstable_by_key(|(at, _)| *at);
    Ok(paths)
}

fn routine_time(name: &str) -> Option<i64> {
    let text = name.strip_prefix("daily-")?.strip_suffix(".db")?;
    let at: i64 = text.parse().ok()?;
    (at >= 0 && text == at.to_string()).then_some(at)
}

fn random_name(name: &str, prefix: &str, extension: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|name| name.strip_suffix(extension))
        .is_some_and(|id| id.len() == 6 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

fn recovery_name(name: &str) -> bool {
    random_name(name, "pre-migration-", ".db")
}

pub(crate) fn require_no_recovery(directory: &Path) -> Result<()> {
    for item in fs::read_dir(directory)? {
        let item = item?;
        let name = item.file_name();
        if name.to_str().is_some_and(|name| {
            let base = strip_sidecar(name);
            recovery_name(base) || routine_time(base).is_some() || migration_staging_name(base)
        }) {
            return Err(StorageError::UnprovenRecovery);
        }
    }
    Ok(())
}

fn migration_staging_name(name: &str) -> bool {
    random_name(name, "pre-migration-", ".tmp")
}

fn recovery_count(directory: &Path) -> Result<usize> {
    let mut count = 0;
    for item in fs::read_dir(directory)? {
        let item = item?;
        if item.file_name().to_str().is_some_and(recovery_name) {
            privacy::check_files(&item.path())?;
            count += 1;
        }
    }
    Ok(count)
}

fn staging_name(name: &str) -> bool {
    random_name(name, ".daily-stage-", ".tmp")
}

fn strip_sidecar(name: &str) -> &str {
    ["-wal", "-shm", "-journal"]
        .into_iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name)
}

fn remove_staging(directory: &Path) -> Result<()> {
    remove_matching(directory, staging_name).map(|_| ())
}

fn remove_matching(directory: &Path, matches: impl Fn(&str) -> bool) -> Result<bool> {
    let mut paths = Vec::new();
    for item in fs::read_dir(directory)? {
        let path = item?.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| matches(strip_sidecar(name)))
        {
            privacy::verify(&path, false)?;
            paths.push(path);
        }
    }
    let mut removed = false;
    for path in paths {
        removed |= remove_verified(&path)?;
    }
    Ok(removed)
}

fn remove_set(path: &Path) -> Result<()> {
    privacy::check_files(path)?;
    for suffix in ["-wal", "-shm", "-journal"] {
        remove_verified(&privacy::sidecar(path, suffix))?;
    }
    remove_verified(path)?;
    Ok(())
}

fn remove_verified(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => {
            privacy::verify(path, false)?;
            fs::remove_file(path)?;
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}
