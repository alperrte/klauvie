use std::{
    fmt, io,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime},
};

use klauvie_core::{NotificationEvent, RegistryLimits};
use klauvie_domain::{ConfigurationId, Provider, Session, SessionKey};
use klauvie_storage::{
    BulkAction, BulkOutcome, BulkTarget, CenterFilter, DeleteConsent, DismissalFilter,
    HistoryFilter, NotificationCursor, NotificationHistoryFilter, PanelTrustRecord, ProjectCount,
    RaisedUsageNotice, RuntimeLease, Sections, SessionCursor, Storage, StorageError,
    WaitingNotification,
};
use tokio::sync::watch;

use crate::{
    Configuration, EventCoordinator, HealthReport, MaintenanceAction, MaintenanceResult,
    PanelCapability, PanelDelivery, PanelTrust, PanelTrustChange, PersistentEventReceiver,
    PipelineError, PipelineStatus, ProviderHealth, ProviderReport, StorageHealth, UsageOverview,
    contract::{
        CAPABILITY_CONTRACT_VERSION, PanelSurface, encode_capabilities, encode_scope,
        encode_surface, production_allowed,
    },
    coordinator::TrustChange,
};

pub(crate) mod snapshot;
#[cfg(test)]
mod tests;
mod transport;
mod trust;
pub use snapshot::{
    CenterEntry, CenterSnapshot, DataSnapshot, NotificationSummary, OverviewEntry, OverviewGroup,
    OverviewSnapshot, SessionFreshness, SessionNotificationsSnapshot, SessionSummary, SessionTally,
    UnixMillis,
};
pub use transport::IpcHealth;
use transport::{RuntimeTransport, Transport};
pub use trust::{PanelTrustStatus, PanelTrustValidity, TrustRejection};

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
    /// Stored approvals could not be read; the runtime started without them.
    pub panel_trust_error: Option<StorageError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    Storage(StorageError),
    Writer(io::ErrorKind),
    Transport(io::ErrorKind),
    Pipeline(PipelineError),
    Trust(TrustRejection),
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
            Self::Trust(rejection) => write!(f, "{rejection}"),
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
    /// Launch attestations. The live list adds valid stored approvals to these.
    panel_trust: Vec<PanelTrust>,
    trust_status: Vec<PanelTrustStatus>,
    trust_error: Option<StorageError>,
    claude_limits: bool,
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
            trust::within_contract(panel_trust),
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
            trust_status: Vec::new(),
            trust_error: None,
            claude_limits: false,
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
        // Approvals are read after the instance lease, so a second instance never sees a
        // half-started store. A read failure starts without them, the safe default.
        (self.trust_status, self.trust_error) = match storage.panel_trust() {
            Ok(records) => (records.iter().map(trust::status).collect(), None),
            Err(error) => (Vec::new(), Some(error)),
        };
        self.claude_limits = storage.reads_claude_account()?;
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
            trust::merge(&self.panel_trust, &self.trust_status),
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
            panel_trust_error: self.trust_error.clone(),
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

    /// A window of the whole notification history, newest first, with true totals.
    pub async fn notification_center(
        &self,
        filter: CenterFilter,
        window: u32,
    ) -> Result<CenterSnapshot, RuntimeError> {
        match self
            .maintenance(MaintenanceAction::NotificationCenter { filter, window })
            .await?
        {
            MaintenanceResult::NotificationCenter(center) => Ok(center),
            _ => unreachable!("centre request returned another result"),
        }
    }

    /// Workspaces whose sessions have notifications, newest first.
    pub async fn notification_projects(&self) -> Result<Vec<ProjectCount>, RuntimeError> {
        match self
            .maintenance(MaintenanceAction::NotificationProjects)
            .await?
        {
            MaintenanceResult::NotificationProjects(projects) => Ok(projects),
            _ => unreachable!("project request returned another result"),
        }
    }

    /// Which of `receipts` (at most 64) are still stored, unread and not dismissed, with the
    /// workspace of their session. Read-only.
    pub async fn waiting_notifications(
        &self,
        receipts: Vec<i64>,
    ) -> Result<Vec<WaitingNotification>, RuntimeError> {
        match self
            .maintenance(MaintenanceAction::WaitingNotifications(receipts))
            .await?
        {
            MaintenanceResult::WaitingNotifications(waiting) => Ok(waiting),
            _ => unreachable!("waiting lookup returned another result"),
        }
    }

    /// The last known limits of every account. They may be old; each says when it was read.
    pub async fn usage(&self) -> Result<UsageOverview, RuntimeError> {
        match self.maintenance(MaintenanceAction::ReadUsage).await? {
            MaintenanceResult::Usage(usage) => Ok(usage),
            _ => unreachable!("usage request returned another result"),
        }
    }

    /// Queues what a provider reported outside its event stream.
    pub fn submit_report(&self, report: ProviderReport) -> Result<(), RuntimeError> {
        let running = self.running.as_ref().ok_or(RuntimeError::NotRunning)?;
        Ok(running.receiver.coordinator().submit_report(report)?)
    }

    pub fn next_usage_notice(&self) -> Option<RaisedUsageNotice> {
        self.running
            .as_ref()?
            .receiver
            .coordinator()
            .next_usage_notice()
    }

    /// The live session, as the registry knows it now. None when the runtime is not running or
    /// the session is unknown.
    pub fn live_session(&self, key: &SessionKey) -> Option<Session> {
        self.running.as_ref()?.receiver.coordinator().session(key)
    }

    /// Known sessions of a provider, the most recently seen first. Empty when the runtime is
    /// not running.
    pub fn recent_sessions(
        &self,
        provider: Provider,
        limit: usize,
    ) -> Vec<(SessionKey, SystemTime)> {
        self.running.as_ref().map_or_else(Vec::new, |running| {
            running
                .receiver
                .coordinator()
                .recent_sessions(provider, limit)
        })
    }

    /// One bounded, atomic step of a bulk notification change. Repeat a matching target while
    /// the outcome reports more work. Deleting also drops the notification from the live queue.
    pub async fn change_notifications(
        &self,
        action: BulkAction,
        target: BulkTarget,
    ) -> Result<BulkOutcome, RuntimeError> {
        match self
            .maintenance(MaintenanceAction::ChangeNotifications { action, target })
            .await?
        {
            MaintenanceResult::NotificationsChanged(outcome) => Ok(outcome),
            _ => unreachable!("bulk change request returned another result"),
        }
    }

    /// Whether the user let Klauvie ask their Claude account for its limits.
    pub fn reads_claude_limits(&self) -> bool {
        self.claude_limits
    }

    /// Only the user's own choice turns this on. Turned off it holds for this run even when
    /// storing it fails; the error is returned for a retry.
    pub async fn set_claude_limits(&mut self, enabled: bool) -> Result<(), RuntimeError> {
        self.claude_limits &= enabled;
        self.run_maintenance(MaintenanceAction::SetClaudeLimits(enabled))
            .await?;
        self.claude_limits = enabled;
        self.revision
            .send_modify(|revision| *revision = revision.saturating_add(1));
        Ok(())
    }

    /// Trust and the Claude limits choice change through their own functions only.
    pub async fn maintenance(
        &self,
        action: MaintenanceAction,
    ) -> Result<MaintenanceResult, RuntimeError> {
        if matches!(
            action,
            MaintenanceAction::PanelTrust(_) | MaintenanceAction::SetClaudeLimits(_)
        ) {
            return Err(StorageError::ApprovalRequired.into());
        }
        self.run_maintenance(action).await
    }

    async fn run_maintenance(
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

    /// A receipt when `configuration`'s hook delivered an authenticated Stop in this run,
    /// trusted or not. Pass it to `ConnectionEvidence::from_confirmed_panel_delivery` for a
    /// `HealthCheck` of the same configuration. Untrusted deliveries change no state and raise
    /// no notification, and a receipt grants no trust.
    pub fn panel_delivery(&self, configuration: &Configuration) -> Option<PanelDelivery> {
        let id = ConfigurationId::new(&configuration.wire_id()).ok()?;
        self.running
            .as_ref()?
            .receiver
            .delivery(configuration.provider, &id)
    }

    /// Stored approvals as last read or changed, including invalid ones the user must remove.
    pub fn panel_trust_status(&self) -> &[PanelTrustStatus] {
        &self.trust_status
    }

    /// Store the user's approval of `capabilities` for one configuration and apply it now.
    ///
    /// Call only after disclosing the capabilities, with `health` from a `HealthCheck` of this
    /// same configuration; a report of another configuration is refused. A verified
    /// connection is a prerequisite, not trust. Every
    /// capability must be allowed by the contract for the declared surface; nothing is
    /// narrowed silently. An existing approval of the configuration is replaced.
    pub async fn approve_panel_trust(
        &mut self,
        configuration: &Configuration,
        surface: PanelSurface,
        capabilities: &[PanelCapability],
        health: HealthReport,
        user_approved: bool,
        now: SystemTime,
    ) -> Result<(), RuntimeError> {
        if !user_approved {
            return Err(RuntimeError::Trust(TrustRejection::NotApproved));
        }
        if !health.verifies(configuration) {
            return Err(RuntimeError::Trust(TrustRejection::HealthNotVerified));
        }
        let provider = configuration.provider;
        if capabilities.is_empty()
            || !capabilities
                .iter()
                .all(|capability| production_allowed(provider, surface, *capability))
        {
            return Err(RuntimeError::Trust(TrustRejection::CapabilityNotAllowed));
        }
        let directory = configuration
            .directory
            .to_str()
            .ok_or(RuntimeError::Trust(TrustRejection::UnsupportedDirectory))?
            .to_owned();
        let record = PanelTrustRecord {
            provider,
            configuration: ConfigurationId::new(&configuration.wire_id())
                .map_err(|_| StorageError::InvalidInput("configuration id"))?,
            scope: encode_scope(configuration.scope),
            surface: encode_surface(surface),
            capabilities: encode_capabilities(capabilities),
            contract_version: CAPABILITY_CONTRACT_VERSION,
            approved_at: now,
            directory,
        };
        self.run_maintenance(MaintenanceAction::PanelTrust(PanelTrustChange(
            TrustChange::Approve(record.clone()),
        )))
        .await?;
        let status = trust::status(&record);
        match self.trust_status.iter_mut().find(|known| {
            known.provider == status.provider && known.configuration == status.configuration
        }) {
            Some(known) => *known = status,
            None => self.trust_status.push(status),
        }
        self.apply_trust();
        Ok(())
    }

    /// Withdraw trust from one configuration, including a launch attestation of it. New events
    /// are observed only at once; its sessions keep their state as last known and existing
    /// notifications stay. The live list narrows before storage is written, so a storage
    /// error leaves trust withdrawn for this run and is returned for a retry.
    pub async fn revoke_panel_trust(
        &mut self,
        provider: Provider,
        configuration: &ConfigurationId,
    ) -> Result<bool, RuntimeError> {
        if self.running.is_none() {
            return Err(RuntimeError::NotRunning);
        }
        let matches = |trust_provider, trust_configuration: &ConfigurationId| {
            trust_provider == provider && trust_configuration == configuration
        };
        self.panel_trust
            .retain(|trust| !matches(trust.provider(), trust.configuration()));
        self.trust_status
            .retain(|status| !matches(status.provider, &status.configuration));
        self.apply_trust();
        match self
            .run_maintenance(MaintenanceAction::PanelTrust(PanelTrustChange(
                TrustChange::Revoke {
                    provider,
                    configuration: configuration.clone(),
                },
            )))
            .await?
        {
            MaintenanceResult::PanelTrustChanged(removed) => Ok(removed),
            _ => unreachable!("trust request returned another result"),
        }
    }

    fn apply_trust(&self) {
        if let Some(running) = &self.running {
            running
                .receiver
                .replace_panel_trust(trust::merge(&self.panel_trust, &self.trust_status));
        }
        self.revision
            .send_modify(|revision| *revision = revision.saturating_add(1));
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
        self.trust_status.clear();
        self.trust_error = None;
        self.claude_limits = false;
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
