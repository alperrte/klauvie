use std::{fs, io::ErrorKind, path::Path};

use crate::{Result, Storage, StorageError, db, privacy};

pub const VACUUM_PAGES: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checkpoint {
    pub busy: bool,
    pub wal_frames: Option<u32>,
    pub checkpointed_frames: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VacuumStep {
    pub free_pages_before: u32,
    pub free_pages_after: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageSize {
    pub database_bytes: u64,
    pub wal_bytes: u64,
    pub shm_bytes: u64,
}

impl Storage {
    /// Passive checkpoint: yields to other readers/writers and reports partial progress.
    pub fn checkpoint(&mut self) -> Result<Checkpoint> {
        let (busy, total, done): (bool, i64, i64) =
            self.connection
                .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?;
        Ok(Checkpoint {
            busy,
            wal_frames: u32::try_from(total).ok(),
            checkpointed_frames: u32::try_from(done).ok(),
        })
    }

    pub fn incremental_vacuum(&mut self, pages: u32) -> Result<VacuumStep> {
        if !(1..=VACUUM_PAGES).contains(&pages) {
            return Err(StorageError::InvalidInput("vacuum pages"));
        }
        let free_pages = || {
            self.connection
                .pragma_query_value(None, "freelist_count", |row| row.get(0))
        };
        let free_pages_before = free_pages()?;
        if free_pages_before > 0 {
            let mut statement = self
                .connection
                .prepare(&format!("PRAGMA incremental_vacuum({pages})"))?;
            let mut rows = statement.query([])?;
            while rows.next()?.is_some() {}
        }
        Ok(VacuumStep {
            free_pages_before,
            free_pages_after: free_pages()?,
        })
    }

    pub fn storage_size(&self) -> Result<StorageSize> {
        let path = self.directory.join(db::FILENAME);
        Ok(StorageSize {
            database_bytes: size(&path)?,
            wal_bytes: size(&privacy::sidecar(&path, "-wal"))?,
            shm_bytes: size(&privacy::sidecar(&path, "-shm"))?,
        })
    }
}

fn size(path: &Path) -> Result<u64> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            privacy::verify(path, false)?;
            Ok(metadata.len())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error.into()),
    }
}
