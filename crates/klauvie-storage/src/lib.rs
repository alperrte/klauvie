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
mod onboarding;
mod privacy;
mod sessions;
mod settings;
mod trust;
mod usage;
mod values;

pub use backups::{
    BackupOutcome, DAILY_INTERVAL, DeleteConsent, ROUTINE_BACKUP_LIMIT, RoutineBackup,
};
pub use db::{RuntimeLease, Storage, WriteTransaction};
pub use error::{Result, StorageError};
pub use events::{EventInsert, StoredEvent};
pub use history::{
    BULK_CHUNK, BulkAction, BulkOutcome, BulkTarget, CenterFilter, CenterPage, CenterRecord,
    CenterSearch, DEFAULT_HISTORY_PAGE, DESK_WINDOW, DashboardOverview, DashboardSection,
    DeskNotifications, DismissalFilter, EventCursor, EventHistoryFilter, HistoryFilter,
    HistoryPage, HistorySnapshot, MAX_BULK_RECEIPTS, MAX_CENTER_PROJECTS, MAX_CENTER_WINDOW,
    MAX_HISTORY_PAGE, MAX_LIVE_SESSIONS, MAX_OVERVIEW_WINDOW, MAX_SEARCH_CHARS,
    MAX_SESSION_NOTIFICATIONS, NotificationCount, NotificationCursor, NotificationHistoryFilter,
    OverviewRequest, OverviewSection, OverviewSession, ProjectCount, ReadFilter, Sections,
    SessionCount, SessionCursor, SessionNotifications, StatusCounts,
};
pub use lifecycle::{ActivityClear, CLEANUP_CHUNK, CleanupStep, ForgetScope};
pub use maintenance::{Checkpoint, StorageSize, VACUUM_PAGES, VacuumStep};
pub use migrations::SCHEMA_VERSION;
pub use notifications::{
    MAX_WAITING_LOOKUP, NotificationView, StoredNotification, WaitingNotification,
};
pub use sessions::LastKnownSession;
pub use settings::RetentionDays;
pub use trust::{MAX_PANEL_TRUST, PanelTrustRecord};
pub use usage::{MAX_USAGE_ACCOUNTS, RaisedUsageNotice, StoredUsageWindow, UsageRecord};
