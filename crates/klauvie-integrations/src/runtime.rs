use std::{
    fmt, io,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use klauvie_core::{NotificationEvent, RegistryLimits};
use klauvie_domain::{ConfigurationId, Provider, SessionKey};
use klauvie_storage::{
    DeleteConsent, DismissalFilter, HistoryFilter, NotificationCursor, NotificationHistoryFilter,
    RuntimeLease, Sections, SessionCursor, Storage, StorageError,
};
use tokio::sync::watch;

use crate::{
    EventCoordinator, MaintenanceAction, MaintenanceResult, PanelCapability, PanelTrust,
    PersistentEventReceiver, PipelineError, PipelineStatus, ProviderHealth, StorageHealth,
};

pub(crate) mod snapshot;
#[cfg(test)]
mod tests;
mod transport;
pub use snapshot::{
    DataSnapshot, NotificationSummary, OverviewEntry, OverviewGroup, OverviewSnapshot,
    SessionFreshness, SessionNotificationsSnapshot, SessionSummary, SessionTally, UnixMillis,
};
pub use transport::IpcHealth;
use transport::{RuntimeTransport, Transport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimePhase {
    Starting,
    MonitoringReady,
    Degraded,
    ShuttingDown,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostIntent {
    HideDashboardToTray,
    ExitKlauvie,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeHealth {
    pub phase: RuntimePhase,
    pub sqlite: StorageHealth,
    pub ipc: IpcHealth,
    pub claude: ProviderHealth,
    pub codex: ProviderHealth,
    pub maintenance_error: Option<StorageError>,
    pub quarantined_recovery_copies: usize,
    pub startup_error: Option<RuntimeError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    Storage(StorageError),
    Writer(io::ErrorKind),
    Transport(io::ErrorKind),
    Pipeline(PipelineError),
    NotRunning,
    ShutdownPending,
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(error) => write!(f, "{error}"),
            Self::Writer(kind) => write!(f, "writer failed: {kind}"),
            Self::Transport(kind) => write!(f, "transport failed: {kind}"),
            Self::Pipeline(error) => write!(f, "{error}"),
            Self::NotRunning => f.write_str("runtime is not accepting requests"),
            Self::ShutdownPending => f.write_str("runtime resources are still draining"),
        }
    }
}

impl std::error::Error for RuntimeError {}

impl From<StorageError> for RuntimeError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

impl From<PipelineError> for RuntimeError {
    fn from(error: PipelineError) -> Self {
        Self::Pipeline(error)
    }
}

pub enum Launch {
    Host(Box<RuntimeHost>),
    /// UI can request focus through a future platform integration.
    FocusExistingInstance,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShutdownOutcome {
    Stopped(PipelineStatus),
    /// An in-flight SQLite transaction or OS operation still owns its resources.
    Draining(PipelineStatus),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SilentPendingSummary {
    pub count: u64,
}

struct Running {
    receiver: Arc<PersistentEventReceiver>,
    transport: Transport,
}

/// Owns startup, manual retry and shutdown. Dropping requests shutdown without blocking.
/// The writer and IPC thread retain the instance lease until they finish releasing resources.
pub struct RuntimeHost {
    lease: Arc<RuntimeLease>,
    transport: RuntimeTransport,
    panel_trust: Vec<PanelTrust>,
    running: Option<Running>,
    startup_error: Option<RuntimeError>,
    revision: watch::Sender<u64>,
    pending_summary: Option<SilentPendingSummary>,
    summary_taken: bool,
    quarantined: usize,
    shutdown_deadline: Option<Instant>,
    last_shutdown: PipelineStatus,
}

impl RuntimeHost {
    #[cfg(windows)]
    pub fn launch_default(panel_trust: Vec<PanelTrust>) -> Result<Launch, RuntimeError> {
        Self::launch(
            RuntimeLease::default_directory()?,
            RuntimeTransport::Native,
            panel_trust,
        )
    }

    /// Opens a standalone storage host for tests and portable callers without exposing native IPC.
    pub fn launch_portable(
        directory: impl AsRef<Path>,
        panel_trust: Vec<PanelTrust>,
    ) -> Result<Launch, RuntimeError> {
        Self::launch(directory, RuntimeTransport::Disabled, panel_trust)
    }

    #[cfg(all(windows, feature = "panel-validation"))]
    pub fn launch_panel_validation(
        directory: impl AsRef<Path>,
        scope: klauvie_ipc::PanelScope,
        panel_trust: Vec<PanelTrust>,
    ) -> Result<Launch, RuntimeError> {
        let directory = directory.as_ref();
        let temporary = std::env::temp_dir()
            .canonicalize()
            .map_err(StorageError::from)?;
        let parent = directory
            .parent()
            .ok_or(StorageError::InsecurePath)?
            .canonicalize()
            .map_err(StorageError::from)?;
        let leaf = directory.file_name().ok_or(StorageError::InsecurePath)?;
        if parent == temporary || !parent.starts_with(&temporary) {
            return Err(StorageError::InsecurePath.into());
        }
        Self::launch(
            parent.join(leaf),
            RuntimeTransport::PanelValidation(scope),
            panel_trust,
        )
    }

    fn launch(
        directory: impl AsRef<Path>,
        transport: RuntimeTransport,
        panel_trust: Vec<PanelTrust>,
    ) -> Result<Launch, RuntimeError> {
        let Some(lease) = RuntimeLease::acquire(directory)? else {
            return Ok(Launch::FocusExistingInstance);
        };
        let mut host = Box::new(Self {
            lease: Arc::new(lease),
            transport,
            panel_trust,
            running: None,
            startup_error: None,
            revision: watch::channel(0).0,
            pending_summary: None,
            summary_taken: false,
            quarantined: 0,
            shutdown_deadline: None,
            last_shutdown: PipelineStatus::default(),
        });
        host.startup_error = host.start().err();
        Ok(Launch::Host(host))
    }

    fn start(&mut self) -> Result<(), RuntimeError> {
        let storage = Storage::open(self.lease.directory())?;
        self.quarantined = storage.quarantined_recovery_count()?;
        let data = storage.history_snapshot(None, None, &pending_filter())?;
        snapshot::read_data(
            data.sessions,
            data.notifications,
            *self.revision.borrow(),
            |_| false,
        )?;
        let pending = storage.pending_notification_count()?;
        let coordinator = EventCoordinator::start_runtime(
            storage,
            RegistryLimits::default(),
            self.lease.clone(),
            self.revision.clone(),
        )
        .map_err(|error| RuntimeError::Writer(error.kind()))?;
        let receiver = Arc::new(PersistentEventReceiver::new(
            coordinator,
            self.panel_trust.clone(),
        ));
        let transport =
            Transport::start(self.transport.clone(), receiver.clone(), self.lease.clone());
        self.running = Some(Running {
            receiver,
            transport,
        });
        self.pending_summary = (pending != 0 && !self.summary_taken)
            .then_some(SilentPendingSummary { count: pending });
        self.revision
            .send_modify(|revision| *revision = revision.saturating_add(1));
        Ok(())
    }

    pub fn health(&self) -> RuntimeHealth {
        let running = self.running.as_ref();
        let ipc = if self.shutdown_deadline.is_some() {
            IpcHealth::Disconnected
        } else {
            running.map_or(IpcHealth::Disconnected, |run| run.transport.health())
        };
        let status = running.map(|run| run.receiver.coordinator().status());
        let sqlite = match &self.startup_error {
            Some(RuntimeError::Storage(StorageError::Busy)) => {
                StorageHealth::Busy(StorageError::Busy)
            }
            Some(RuntimeError::Storage(error)) => StorageHealth::ManualRetryRequired(error.clone()),
            _ => status.as_ref().map_or_else(
                || self.last_shutdown.storage_health.clone(),
                |status| status.storage_health.clone(),
            ),
        };
        let phase = match (
            running,
            self.shutdown_deadline,
            &self.startup_error,
            &sqlite,
            ipc,
        ) {
            (Some(_), Some(_), _, _, _) => RuntimePhase::ShuttingDown,
            (_, _, Some(_), _, _) => RuntimePhase::Degraded,
            (None, _, _, _, _) => RuntimePhase::Stopped,
            (_, _, _, StorageHealth::ManualRetryRequired(_) | StorageHealth::Busy(_), _) => {
                RuntimePhase::Degraded
            }
            (_, _, _, _, IpcHealth::Ready) => RuntimePhase::MonitoringReady,
            (_, _, _, _, IpcHealth::Disconnected | IpcHealth::Retrying { .. }) => {
                RuntimePhase::Starting
            }
            _ => RuntimePhase::Degraded,
        };
        let provider = |provider| {
            running.map_or(ProviderHealth::Unknown, |run| {
                run.receiver.provider_health(provider)
            })
        };
        RuntimeHealth {
            phase,
            sqlite,
            ipc,
            claude: provider(Provider::Claude),
            codex: provider(Provider::Codex),
            maintenance_error: status.and_then(|status| status.maintenance_error),
            quarantined_recovery_copies: self.quarantined,
            startup_error: self.startup_error.clone(),
        }
    }

    /// Subscribe first, fetch a data snapshot next, then compare its revision with the watch value.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.revision.subscribe()
    }

    pub async fn snapshot(
        &self,
        sessions: Option<SessionCursor>,
        notifications: Option<NotificationCursor>,
        notification_filter: Option<NotificationHistoryFilter>,
    ) -> Result<DataSnapshot, RuntimeError> {
        match self
            .maintenance(MaintenanceAction::Snapshot {
                sessions,
                notifications,
                notification_filter: notification_filter.unwrap_or_else(pending_filter),
            })
            .await?
        {
            MaintenanceResult::Snapshot(snapshot) => Ok(snapshot),
            _ => unreachable!("snapshot request returned another result"),
        }
    }

    /// One consistent dashboard read of the first `windows` sessions of each section. The
    /// result replaces any earlier overview; ask again with larger windows to see more.
    /// Notifications are the active ones of the same provider filter.
    pub async fn dashboard_overview(
        &self,
        provider: Option<Provider>,
        windows: Sections<u32>,
    ) -> Result<OverviewSnapshot, RuntimeError> {
        let notification_filter = NotificationHistoryFilter {
            history: HistoryFilter {
                provider,
                ..Default::default()
            },
            ..pending_filter()
        };
        match self
            .maintenance(MaintenanceAction::DashboardOverview {
                provider,
                windows,
                notification_filter,
            })
            .await?
        {
            MaintenanceResult::DashboardOverview(overview) => Ok(overview),
            _ => unreachable!("overview request returned another result"),
        }
    }

    /// The first `active` and `dismissed` notifications of one session, whatever the global
    /// notification list holds.
    pub async fn session_notifications(
        &self,
        session: SessionKey,
        active: u32,
        dismissed: u32,
    ) -> Result<SessionNotificationsSnapshot, RuntimeError> {
        match self
            .maintenance(MaintenanceAction::SessionNotifications {
                session,
                active,
                dismissed,
            })
            .await?
        {
            MaintenanceResult::SessionNotifications(notifications) => Ok(notifications),
            _ => unreachable!("session notification request returned another result"),
        }
    }

    pub async fn maintenance(
        &self,
        action: MaintenanceAction,
    ) -> Result<MaintenanceResult, RuntimeError> {
        let running = self.running.as_ref().ok_or(RuntimeError::NotRunning)?;
        let completion = running.receiver.coordinator().request_maintenance(action)?;
        Ok(completion.await.map_err(|_| PipelineError::Stopped)??)
    }

    pub fn take_silent_pending_summary(&mut self) -> Option<SilentPendingSummary> {
        let summary = self.pending_summary.take();
        self.summary_taken |= summary.is_some();
        summary
    }

    pub fn next_live_notification(&self) -> Option<NotificationEvent> {
        self.running
            .as_ref()?
            .receiver
            .coordinator()
            .next_notification()
    }

    /// False includes unsupported and still-unverified events. An IPC probe never changes this.
    pub fn capability_verified(
        &self,
        provider: Provider,
        config: &ConfigurationId,
        capability: PanelCapability,
    ) -> bool {
        self.running.as_ref().is_some_and(|run| {
            run.receiver
                .capability_verified(provider, config, capability)
        })
    }

    /// An explicit retry closes any old resources, then opens the existing DB through migrations.
    pub fn retry(&mut self) -> Result<(), RuntimeError> {
        if matches!(self.shutdown()?, ShutdownOutcome::Draining(_)) {
            return Err(RuntimeError::ShutdownPending);
        }
        self.shutdown_deadline = None;
        self.pending_summary = None;
        self.startup_error = self.start().err();
        self.startup_error.clone().map_or(Ok(()), Err)
    }

    pub fn handle_intent(
        &mut self,
        intent: HostIntent,
    ) -> Result<Option<ShutdownOutcome>, RuntimeError> {
        match intent {
            HostIntent::HideDashboardToTray => Ok(None),
            HostIntent::ExitKlauvie => self.shutdown().map(Some),
        }
    }

    pub fn shutdown(&mut self) -> Result<ShutdownOutcome, RuntimeError> {
        let Some(running) = &mut self.running else {
            return Ok(ShutdownOutcome::Stopped(self.last_shutdown.clone()));
        };
        running.transport.close();
        let coordinator = running.receiver.coordinator();
        let deadline = *self
            .shutdown_deadline
            .get_or_insert_with(|| coordinator.begin_shutdown());
        loop {
            let transport_finished = running
                .transport
                .poll_closed()
                .map_err(|error| RuntimeError::Transport(error.kind()))?;
            if let Some(status) = coordinator.poll_shutdown()?
                && transport_finished
            {
                self.running = None;
                self.last_shutdown = status.clone();
                return Ok(ShutdownOutcome::Stopped(status));
            }
            if Instant::now() >= deadline {
                return Ok(ShutdownOutcome::Draining(coordinator.status()));
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn delete_all_local_data(&mut self, consent: DeleteConsent) -> Result<usize, RuntimeError> {
        if consent != DeleteConsent::Confirmed {
            return Err(StorageError::ApprovalRequired.into());
        }
        if matches!(self.shutdown()?, ShutdownOutcome::Draining(_)) {
            return Err(RuntimeError::ShutdownPending);
        }
        let lease = Arc::get_mut(&mut self.lease).ok_or(RuntimeError::ShutdownPending)?;
        let removed = lease.delete_all_local_data(consent)?;
        self.pending_summary = None;
        self.quarantined = 0;
        self.startup_error = None;
        self.last_shutdown = PipelineStatus::default();
        self.revision
            .send_modify(|revision| *revision = revision.saturating_add(1));
        Ok(removed)
    }
}

impl Drop for RuntimeHost {
    fn drop(&mut self) {
        if let Some(running) = &mut self.running {
            running.transport.close();
            running.receiver.coordinator().begin_shutdown();
        }
    }
}

fn pending_filter() -> NotificationHistoryFilter {
    NotificationHistoryFilter {
        dismissal: DismissalFilter::Active,
        ..Default::default()
    }
}
