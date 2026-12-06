use std::{fs, path::Path, time::Duration};

use rusqlite::{Connection, OpenFlags, TransactionBehavior};

use crate::{Result, StorageError, migrations, privacy};

pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_millis(500);
const FILENAME: &str = "klauvie.db";

pub struct Storage {
    pub(crate) connection: Connection,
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
        Ok(Self { connection })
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
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = write(&WriteTransaction {
            connection: &transaction,
        })?;
        transaction.commit()?;
        Ok(result)
    }
}

/// Writes are only exposed inside a storage transaction.
pub struct WriteTransaction<'a> {
    pub(crate) connection: &'a Connection,
}

pub(crate) fn connect(path: &Path, access: OpenFlags) -> Result<Connection> {
    let connection = Connection::open_with_flags(path, access | OpenFlags::SQLITE_OPEN_NOFOLLOW)?;
    connection.busy_timeout(BUSY_TIMEOUT)?;
    connection.pragma_update(None, "synchronous", "FULL")?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "trusted_schema", false)?;
    connection.pragma_update(None, "temp_store", "MEMORY")?;
    Ok(connection)
}
