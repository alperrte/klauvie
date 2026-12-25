use std::time::{Duration, SystemTime, UNIX_EPOCH};

use klauvie_domain::{
    ActivityCategory, AgentKind, AttentionKind, OnboardingStatus, Provider, TaskKind,
};
use rusqlite::Row;

use crate::{Result, StorageError};

pub(crate) fn to_utc(time: SystemTime) -> Result<i64> {
    let micros = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_micros() as i128,
        Err(error) => -(error.duration().as_nanos().div_ceil(1000) as i128),
    };
    i64::try_from(micros).map_err(|_| StorageError::InvalidInput("UTC timestamp"))
}

pub(crate) fn from_utc(micros: i64) -> Result<SystemTime> {
    let age = Duration::from_micros(micros.unsigned_abs());
    if micros >= 0 {
        UNIX_EPOCH.checked_add(age)
    } else {
        UNIX_EPOCH.checked_sub(age)
    }
    .ok_or(StorageError::InvalidSchema)
}

pub(crate) fn page_size(limit: u32) -> Result<u32> {
    if (1..=500).contains(&limit) {
        Ok(limit)
    } else {
        Err(StorageError::InvalidInput("page limit"))
    }
}

pub(crate) fn cursor(cursor: Option<i64>) -> Result<i64> {
    match cursor {
        None => Ok(0),
        Some(id) if id > 0 => Ok(id),
        _ => Err(StorageError::InvalidInput("cursor")),
    }
}

macro_rules! codes {
    ($encode:ident, $decode:ident, $ty:ident { $($variant:ident = $number:literal),+ $(,)? }) => {
        pub(crate) fn $encode(value: $ty) -> i64 {
            match value { $($ty::$variant => $number),+ }
        }
        pub(crate) fn $decode(value: i64) -> Result<$ty> {
            match value {
                $($number => Ok($ty::$variant)),+,
                _ => Err(StorageError::InvalidSchema),
            }
        }
    }
}

codes!(provider, decode_provider, Provider { Claude = 1, Codex = 2 });
codes!(attention, decode_attention, AttentionKind { Question = 1, Permission = 2, Other = 3 });
codes!(agent_kind, decode_agent_kind, AgentKind {
    Subagent = 1, Workflow = 2, Teammate = 3, CloudSession = 4
});
codes!(task_kind, decode_task_kind, TaskKind { Agent = 1, Shell = 2, Other = 3 });
codes!(category, decode_category, ActivityCategory {
    FileRead = 1, FileEdit = 2, CommandExecution = 3, Search = 4, ToolActivity = 5, Other = 6
});
codes!(onboarding_status, decode_onboarding_status, OnboardingStatus {
    NotStarted = 0, InProgress = 1, Completed = 2, Skipped = 3, NotRequired = 4
});

pub(crate) fn required_id<T>(
    row: &Row<'_>,
    index: usize,
    parse: impl FnOnce(&str) -> std::result::Result<T, klauvie_domain::InvalidIdentifier>,
) -> Result<T> {
    parse(
        row.get_ref(index)?
            .as_str()
            .map_err(|_| StorageError::InvalidSchema)?,
    )
    .map_err(|_| StorageError::InvalidSchema)
}

pub(crate) fn optional_id<T>(
    row: &Row<'_>,
    index: usize,
    parse: impl FnOnce(&str) -> std::result::Result<T, klauvie_domain::InvalidIdentifier>,
) -> Result<Option<T>> {
    if row.get_ref(index)? == rusqlite::types::ValueRef::Null {
        Ok(None)
    } else {
        required_id(row, index, parse).map(Some)
    }
}
