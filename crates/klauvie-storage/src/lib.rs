#![forbid(unsafe_code)]

mod backups;
mod checkpoints;
mod db;
mod error;
mod events;
mod history;
mod lifecycle;
mod maintenance;
mod migrations;
mod notification_content;
mod notifications;
mod privacy;
mod sessions;
mod settings;
mod trust;
mod values;

pub use backups::{
    BackupOutcome, DAILY_INTERVAL, DeleteConsent, ROUTINE_BACKUP_LIMIT, RoutineBackup,
};
pub use db::{RuntimeLease, Storage, WriteTransaction};
pub use error::{Result, StorageError};
pub use events::{EventInsert, StoredEvent};
pub use history::{
    DEFAULT_HISTORY_PAGE, DashboardOverview, DashboardSection, DismissalFilter, EventCursor,
    EventHistoryFilter, HistoryFilter, HistoryPage, HistorySnapshot, MAX_HISTORY_PAGE,
    MAX_LIVE_SESSIONS, MAX_OVERVIEW_WINDOW, MAX_SESSION_NOTIFICATIONS, NotificationCount,
    NotificationCursor, NotificationHistoryFilter, OverviewRequest, OverviewSection,
    OverviewSession, ReadFilter, Sections, SessionCount, SessionCursor, SessionNotifications,
};
pub use lifecycle::{ActivityClear, CLEANUP_CHUNK, CleanupStep};
pub use maintenance::{Checkpoint, StorageSize, VACUUM_PAGES, VacuumStep};
pub use migrations::SCHEMA_VERSION;
pub use notifications::{NotificationView, StoredNotification};
pub use sessions::LastKnownSession;
pub use settings::RetentionDays;
pub use trust::{MAX_PANEL_TRUST, PanelTrustRecord};
