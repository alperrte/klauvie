use std::{fmt, io};

pub type Result<T> = std::result::Result<T, StorageError>;

/// Diagnostics carry codes and static descriptions, without paths or SQLite messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    InvalidInput(&'static str),
    InvalidSchema,
    UnsupportedSchema(i64),
    InsecurePath,
    ApprovalRequired,
    UnprovenRecovery,
    MissingLocalAppData,
    Busy,
    Io(io::ErrorKind),
    Database(rusqlite::ErrorCode),
    Migration { version: i64, cause: Box<Self> },
}

impl StorageError {
    /// An invalid write can be rejected without declaring the SQLite connection broken.
    pub fn is_write_rejection(&self) -> bool {
        matches!(
            self,
            Self::InvalidInput(_) | Self::Database(rusqlite::ErrorCode::ConstraintViolation)
        )
    }
}

impl From<io::Error> for StorageError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}

impl From<rusqlite::Error> for StorageError {
    fn from(error: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode;
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy,
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => Self::InvalidSchema,
            Some(code) => Self::Database(code),
            None => Self::InvalidSchema,
        }
    }
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(field) => write!(f, "invalid storage input: {field}"),
            Self::InvalidSchema => f.write_str("invalid Klauvie database schema or record"),
            Self::UnsupportedSchema(version) => {
                write!(f, "unsupported database schema version {version}")
            }
            Self::InsecurePath => f.write_str("could not establish private database storage"),
            Self::ApprovalRequired => {
                f.write_str("explicit approval is required to delete local data")
            }
            Self::UnprovenRecovery => {
                f.write_str("recovery snapshot cannot prove current retention and deletion rules")
            }
            Self::MissingLocalAppData => f.write_str("LOCALAPPDATA is unavailable"),
            Self::Busy => f.write_str("database is busy"),
            Self::Io(kind) => write!(f, "storage I/O failed: {kind}"),
            Self::Database(code) => write!(f, "SQLite operation failed: {code:?}"),
            Self::Migration { version, cause } => write!(f, "migration {version} failed: {cause}"),
        }
    }
}

impl std::error::Error for StorageError {}
