use std::{
    cell::RefCell,
    fs::{self, File, TryLockError},
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, OpenFlags, TransactionBehavior};

use crate::{Result, StorageError, migrations, privacy};

pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_millis(500);
pub(crate) const FILENAME: &str = "klauvie.db";
pub(crate) const ACCESS_LOCK: &str = ".klauvie-access.lock";
pub(crate) const LIFECYCLE_LOCK: &str = ".klauvie-lifecycle.lock";

pub struct Storage {
    pub(crate) connection: Connection,
    pub(crate) directory: PathBuf,
    _access: File,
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
        let local_app_data =
            std::env::var_os("LOCALAPPDATA").ok_or(StorageError::MissingLocalAppData)?;
        let root = privacy::directory(&Path::new(&local_app_data).join("Klauvie"))?;
        Self::open(root.join("data"))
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

/// Writes are only exposed inside a storage transaction.
pub struct WriteTransaction<'a> {
    pub(crate) connection: &'a Connection,
    pub(crate) directory: &'a Path,
    lifecycle: &'a RefCell<Option<File>>,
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

pub(crate) fn lock(directory: &Path, name: &str, shared: bool, create: bool) -> Result<File> {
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
        Ok(()) => Ok(file),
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
