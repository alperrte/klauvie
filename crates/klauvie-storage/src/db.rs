use std::{
    cell::RefCell,
    fs::{self, File, TryLockError},
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, OpenFlags, TransactionBehavior};

use crate::{Result, StorageError, migrations, privacy};

pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_millis(500);
pub(crate) const FILENAME: &str = "klauvie.db";
pub(crate) const ACCESS_LOCK: &str = ".klauvie-access.lock";
pub(crate) const LIFECYCLE_LOCK: &str = ".klauvie-lifecycle.lock";
pub(crate) const INSTANCE_LOCK: &str = ".klauvie-runtime.lock";

/// A locked file that is unlocked when dropped. Closing it is not enough: on Unix a process started
/// by another thread holds a copy of every open handle until it runs its own program, and the lock
/// would stay until then.
pub(crate) struct LockedFile(File);

impl Drop for LockedFile {
    fn drop(&mut self) {
        // Should this fail, closing the file still ends the lock.
        let _ = self.0.unlock();
    }
}

/// Owned by the host and any draining worker. Dropping the last owner releases ownership.
pub struct RuntimeLease {
    directory: PathBuf,
    _file: LockedFile,
}

impl RuntimeLease {
    pub fn acquire(directory: impl AsRef<Path>) -> Result<Option<Self>> {
        let directory = privacy::directory(directory.as_ref())?;
        // Check for an external deletion before interpreting instance contention as an existing host.
        let _access = lock(&directory, ACCESS_LOCK, true, true)?;
        match lock(&directory, INSTANCE_LOCK, false, true) {
            Ok(file) => Ok(Some(Self {
                directory,
                _file: file,
            })),
            Err(StorageError::Busy) => Ok(None),
            Err(error) => Err(error),
        }
    }

    #[cfg(windows)]
    pub fn default_directory() -> Result<PathBuf> {
        let local = std::env::var_os("LOCALAPPDATA").ok_or(StorageError::MissingLocalAppData)?;
        Ok(privacy::directory(&Path::new(&local).join("Klauvie"))?.join("data"))
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }
}

pub struct Storage {
    pub(crate) connection: Connection,
    pub(crate) directory: PathBuf,
    _access: LockedFile,
}

impl Storage {
    /// The transactional coordinator can select a shorter contention budget.
    pub fn set_busy_timeout(&mut self, timeout: Duration) -> Result<()> {
        if timeout > BUSY_TIMEOUT {
            return Err(StorageError::InvalidInput("busy timeout"));
        }
        self.connection.busy_timeout(timeout)?;
        Ok(())
    }
    /// Open a dedicated private data directory, creating it if its parent exists.
    pub fn open(data_directory: impl AsRef<Path>) -> Result<Self> {
        let directory = privacy::directory(data_directory.as_ref())?;
        let access = lock(&directory, ACCESS_LOCK, true, true)?;
        let path = directory.join(FILENAME);
        privacy::check_files(&path)?;
        // Preserve orphaned journals and recovery copies when the primary is missing or empty.
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.len() == 0 => require_no_recovery(&directory, &path)?,
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                require_no_recovery(&directory, &path)?;
            }
            Err(error) => return Err(error.into()),
        }
        privacy::prepare_database(&path)?;
        if fs::metadata(&path)?.len() > 0 {
            let mut read_only = connect(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            migrations::preflight(&mut read_only)?;
        }
        let mut connection = connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        migrations::initialize(&mut connection, &path)?;
        let mode: String =
            connection.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(StorageError::InvalidSchema);
        }
        privacy::check_files(&path)?;
        Ok(Self {
            connection,
            directory,
            _access: access,
        })
    }

    /// Production data directory on Windows. Tests supply a dedicated temporary directory.
    #[cfg(windows)]
    pub fn open_default() -> Result<Self> {
        Self::open(RuntimeLease::default_directory()?)
    }

    /// The closure can commit an event, its session summary and its notification atomically.
    /// The returned value is available only after SQLite commits successfully.
    pub fn transaction<T>(
        &mut self,
        write: impl FnOnce(&WriteTransaction<'_>) -> Result<T>,
    ) -> Result<T> {
        let lifecycle = RefCell::new(None);
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = write(&WriteTransaction {
            connection: &transaction,
            directory: &self.directory,
            lifecycle: &lifecycle,
        })?;
        transaction.commit()?;
        Ok(result)
    }
}

fn require_no_recovery(directory: &Path, path: &Path) -> Result<()> {
    for suffix in ["-wal", "-shm", "-journal"] {
        if privacy::sidecar(path, suffix).try_exists()? {
            return Err(StorageError::UnprovenRecovery);
        }
    }
    crate::backups::require_no_recovery(directory)
}

/// Writes are only exposed inside a storage transaction.
pub struct WriteTransaction<'a> {
    pub(crate) connection: &'a Connection,
    pub(crate) directory: &'a Path,
    lifecycle: &'a RefCell<Option<LockedFile>>,
}

impl WriteTransaction<'_> {
    pub(crate) fn lock_lifecycle(&self) -> Result<()> {
        let mut guard = self.lifecycle.borrow_mut();
        if guard.is_none() {
            *guard = Some(crate::backups::lifecycle_lock(self.directory)?);
        }
        Ok(())
    }
}

pub(crate) fn lock(directory: &Path, name: &str, shared: bool, create: bool) -> Result<LockedFile> {
    let path = directory.join(name);
    if create {
        privacy::prepare_file(&path)?;
    } else {
        privacy::verify(&path, false)?;
    }
    let file = File::options().read(true).write(true).open(path)?;
    let result = if shared {
        file.try_lock_shared()
    } else {
        file.try_lock()
    };
    match result {
        Ok(()) => Ok(LockedFile(file)),
        Err(TryLockError::WouldBlock) => Err(StorageError::Busy),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

pub(crate) fn connect(path: &Path, access: OpenFlags) -> Result<Connection> {
    let connection = Connection::open_with_flags(path, access | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    connection.busy_timeout(BUSY_TIMEOUT)?;
    connection.pragma_update(None, "synchronous", "FULL")?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "trusted_schema", false)?;
    connection.pragma_update(None, "temp_store", "MEMORY")?;
    connection.pragma_update(None, "secure_delete", true)?;
    Ok(connection)
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn a_connection_closing_in_the_middle_of_the_check_is_not_an_insecure_path() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("data");
        let database = path.join(FILENAME);
        for _ in 0..60 {
            let closing = Storage::open(&path).unwrap();
            thread::scope(|scope| {
                let check = scope.spawn(|| {
                    while privacy::sidecar(&database, "-wal").exists() {
                        privacy::check_files(&database)?;
                    }
                    privacy::check_files(&database)
                });
                drop(closing);
                assert_eq!(check.join().unwrap(), Ok(()));
            });
        }
    }

    #[test]
    fn a_lease_ends_with_its_owner_even_if_a_starting_process_inherited_the_handle() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("data");
        let lease = RuntimeLease::acquire(&path).unwrap().unwrap();
        // What a process forked by another thread holds until it runs its own program.
        let inherited = lease._file.0.try_clone().unwrap();
        assert!(RuntimeLease::acquire(&path).unwrap().is_none());
        drop(lease);
        assert!(RuntimeLease::acquire(&path).unwrap().is_some());
        drop(inherited);
    }

    #[test]
    fn an_external_delete_is_busy_instead_of_looking_like_an_existing_runtime() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("private");
        drop(Storage::open(&path).unwrap());
        let path = privacy::existing_directory(&path).unwrap();
        let access = lock(&path, ACCESS_LOCK, false, false).unwrap();
        let instance = lock(&path, INSTANCE_LOCK, true, true).unwrap();
        assert!(matches!(
            RuntimeLease::acquire(&path),
            Err(StorageError::Busy)
        ));
        drop((instance, access));
        assert!(RuntimeLease::acquire(&path).unwrap().is_some());
    }
}
