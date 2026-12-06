use crate::{Result, Storage, StorageError, WriteTransaction};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RetentionDays {
    #[default]
    Seven,
    Thirty,
}

impl RetentionDays {
    pub const fn days(self) -> u32 {
        match self {
            Self::Seven => 7,
            Self::Thirty => 30,
        }
    }
}

impl Storage {
    pub fn retention_days(&self) -> Result<RetentionDays> {
        match self.connection.query_row(
            "SELECT retention_days FROM settings WHERE id = 1",
            [],
            |row| row.get::<_, i64>(0),
        )? {
            7 => Ok(RetentionDays::Seven),
            30 => Ok(RetentionDays::Thirty),
            _ => Err(StorageError::InvalidSchema),
        }
    }
}

impl WriteTransaction<'_> {
    pub fn set_retention_days(&self, retention: RetentionDays) -> Result<()> {
        if self.connection.execute(
            "UPDATE settings SET retention_days = ?1 WHERE id = 1",
            [retention.days()],
        )? != 1
        {
            return Err(StorageError::InvalidSchema);
        }
        Ok(())
    }
}
