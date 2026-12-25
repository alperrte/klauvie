//! RuntimeService: one actor thread owns the `RuntimeHost`. Callers send requests through a
//! bounded queue and await a one-shot reply, so the host's single maintenance slot is never
//! raced by concurrent UI commands.

use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    future::{Future, pending},
    io,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc as std_mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

use klauvie_domain::{Provider, SessionKey, SessionName, SessionTitle, UsageReport};
use klauvie_integrations::{
    CodexReading, Configuration, Discovery, Launch, MaintenanceAction, MaintenanceResult, NoLimits,
    PanelCapability, PipelineError, ProviderReadError, RuntimeError, RuntimeHost, ShutdownOutcome,
    SilentPendingSummary,
};
use klauvie_storage::{
    BulkAction, BulkTarget, DashboardSection, ForgetScope, MAX_OVERVIEW_WINDOW,
    MAX_SESSION_NOTIFICATIONS, RetentionDays, Sections,
};
use tokio::sync::{mpsc, oneshot, watch};

mod claude_limits;
mod codex;
mod limits;
mod onboarding;
mod popups;
mod schedule;
mod titles;

use crate::{
    AppError, InputField, TrustProblem,
    bridge_setup::{self, BridgeSetup},
    center::{self, Projects},
    dto::{
        AccountLimitsView, CENTER_MAX, CenterQuery, CenterView, ChangeAction, ChangeOutcome,
        ChangeTarget, ConfigurationRef, DashboardView, EditorView, EnvironmentView, ForgetTarget,
        HealthView, MAX_SELECTION, MutationOutcome, NotificationChange, NotificationList,
        OnboardingChange, OnboardingView, PopupEvent, PopupId, PopupView, ProviderFilter, Receipt,
        Retention, Revision, SectionKind, SessionNotificationsView, SessionRef, SetupKind,
        SetupPlanView, TrustApproval, TrustView, UsageView,
    },
    environment::{self, Scans},
    folder::{FolderProblem, LocalDirectory, local_directory},
    mapping::{self, provider_view},
    setup::Setup,
    show_session::SessionTarget,
    trust::{self, TrustChecks},
    usage,
};

/// Requests beyond this many queued ones are refused with `AppError::Busy`.
pub const QUEUE_CAPACITY: usize = 32;
/// Pause between attempts while the runtime's single maintenance slot is occupied.
const SLOT_RETRY: Duration = Duration::from_millis(10);
/// A session's folder opens at most once in this interval.
pub const FOLDER_INTERVAL: Duration = Duration::from_secs(1);

/// How many items a list shows first, how many each "show more" adds and the most it shows.
/// Past the maximum the list only reports its total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowPolicy {
    pub start: u32,
    pub step: u32,
    pub max: u32,
}

impl WindowPolicy {
    fn grow(self, window: u32) -> u32 {
        window.saturating_add(self.step).min(self.max)
    }
}

/// Waiting, ready-to-review and last-known sessions: the sections a user must not miss.
pub const PRIORITY_SECTION_WINDOW: WindowPolicy = WindowPolicy {
    start: 200,
    step: 200,
    max: MAX_OVERVIEW_WINDOW,
};
/// Activity and other sessions.
pub const OTHER_SECTION_WINDOW: WindowPolicy = WindowPolicy {
    start: 50,
    step: 50,
    max: 200,
};
/// Each notification list of the session drawer.
pub const DRAWER_WINDOW: WindowPolicy = WindowPolicy {
    start: 50,
    step: 50,
    max: MAX_SESSION_NOTIFICATIONS,
};

pub fn section_window(section: SectionKind) -> WindowPolicy {
    match section {
        SectionKind::Waiting | SectionKind::Review | SectionKind::LastKnown => {
            PRIORITY_SECTION_WINDOW
        }
        SectionKind::Activity | SectionKind::Other => OTHER_SECTION_WINDOW,
    }
}

fn policy(section: DashboardSection) -> WindowPolicy {
    match section {
        DashboardSection::Waiting | DashboardSection::Review | DashboardSection::LastKnown => {
            PRIORITY_SECTION_WINDOW
        }
        DashboardSection::Activity | DashboardSection::Other => OTHER_SECTION_WINDOW,
    }
}

fn initial_windows() -> Sections<u32> {
    Sections::<u32>::default().map(|section, _| policy(section).start)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceConfig {
    /// Deadline for dashboard and health reads, counted from enqueueing.
    pub read_timeout: Duration,
    /// Deadline for mark-read, dismiss and retry, counted from enqueueing.
    pub maintenance_timeout: Duration,
    /// Revision changes within this window produce one change event.
    pub revision_debounce: Duration,
    /// Ask the installed Codex for its limits and titles. Off by default, so only the desktop
    /// application ever starts another program.
    pub read_codex: bool,
    /// Ask the installed Claude Code for the account's limits once the user has turned that on.
    /// Off by default: only the desktop application's `personal-claude-limits` feature sets it.
    pub read_claude_limits: bool,
    /// Ask an open VS Code window for the names of Claude conversations. Off by default, so
    /// only the desktop application uses the folder shared with the extension.
    pub read_claude_titles: bool,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            read_timeout: Duration::from_secs(5),
            maintenance_timeout: Duration::from_secs(10),
            revision_debounce: Duration::from_millis(16),
            read_codex: false,
            read_claude_limits: false,
            read_claude_titles: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownReport {
    /// The runtime released its resources, or never owned any.
    Stopped,
    /// Work is still draining in the background. The instance lease stays held until it ends.
    Draining,
    /// The runtime reported an error while stopping.
    Failed,
    /// The actor did not answer within the wait budget.
    TimedOut,
}

/// Commands the desktop shell exposes. A fake implementation backs UI command tests.
///
/// Every method queues its request before returning, so the returned future borrows nothing.
pub trait DashboardBackend: Send + Sync + 'static {
    /// A fresh view with the current provider filter and section windows. It replaces any
    /// earlier view.
    fn dashboard(&self) -> impl Future<Output = Result<DashboardView, AppError>> + Send + 'static;
    /// Sets the provider filter and returns a fresh view. A different provider starts every
    /// section window again.
    fn select_provider(
        &self,
        provider: ProviderFilter,
    ) -> impl Future<Output = Result<DashboardView, AppError>> + Send + 'static;
    /// Grows one section's window by its step, up to its maximum, and returns a fresh view.
    /// Later views keep the larger window.
    fn show_more_sessions(
        &self,
        section: SectionKind,
    ) -> impl Future<Output = Result<DashboardView, AppError>> + Send + 'static;
    /// The session drawer's notifications. Opening another session starts its windows again;
    /// the same session keeps them.
    fn session_notifications(
        &self,
        session: SessionRef,
    ) -> impl Future<Output = Result<SessionNotificationsView, AppError>> + Send + 'static;
    /// Grows one drawer list of this session by its step and returns a fresh drawer view.
    fn show_more_notifications(
        &self,
        session: SessionRef,
        list: NotificationList,
    ) -> impl Future<Output = Result<SessionNotificationsView, AppError>> + Send + 'static;
    fn health(&self) -> impl Future<Output = Result<HealthView, AppError>> + Send + 'static;
    /// A window of the whole notification history with the query's filters, newest first,
    /// with true totals. Remembers the receipts it shows so later changes can name them.
    fn notification_center(
        &self,
        query: CenterQuery,
    ) -> impl Future<Output = Result<CenterView, AppError>> + Send + 'static;
    /// Marks read or unread, dismisses or permanently deletes the named notifications, or
    /// everything matching a filter up to the last centre read. Never touches sessions, agent
    /// states, panel trust or hook settings.
    fn change_notifications(
        &self,
        change: NotificationChange,
    ) -> impl Future<Output = Result<ChangeOutcome, AppError>> + Send + 'static;
    fn mark_read(
        &self,
        receipt: Receipt,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static;
    fn dismiss(
        &self,
        receipt: Receipt,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static;
    /// Gives a session in the most recent dashboard view or drawer the user's own name, or
    /// removes it with `None`. Only the name changes; the session number stays.
    fn rename_session(
        &self,
        session: SessionRef,
        name: Option<String>,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static;
    /// Hides a session in the most recent dashboard view from the dashboard until the
    /// provider reports it again. Nothing is deleted.
    fn hide_session(
        &self,
        session: SessionRef,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static;
    /// Permanently deletes finished history: its events, notifications, number and name. A
    /// session open in this run is never deleted. `affected` counts deleted sessions.
    fn forget_sessions(
        &self,
        target: ForgetTarget,
    ) -> impl Future<Output = Result<ChangeOutcome, AppError>> + Send + 'static;
    /// How long finished history is kept.
    fn retention(&self) -> impl Future<Output = Result<Retention, AppError>> + Send + 'static;
    /// Keeps finished history 7 or 30 days. A shorter period also removes routine backups
    /// that hold older history; the next cleanup applies it.
    fn set_retention(
        &self,
        retention: Retention,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static;
    /// The last known plan limits of every provider and why one has none. Reads what is
    /// stored; it never asks a provider.
    fn usage(&self) -> impl Future<Output = Result<UsageView, AppError>> + Send + 'static;
    /// Turns the notices about limits that run low on or off. The limits stay visible.
    fn set_usage_notices(
        &self,
        enabled: bool,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static;
    /// Whether the user's Claude account may be asked for its limits. Turning it on needs an
    /// approved connection of that account.
    fn set_claude_limits(
        &self,
        enabled: bool,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static;
    /// How far the first setup came. Finished steps say nothing about a connection.
    fn onboarding(&self)
    -> impl Future<Output = Result<OnboardingView, AppError>> + Send + 'static;
    /// Moves the first setup on, leaves it or starts it again. Changes only its own progress:
    /// no preference, history, hook or approval.
    fn change_onboarding(
        &self,
        change: OnboardingChange,
    ) -> impl Future<Output = Result<OnboardingView, AppError>> + Send + 'static;
    /// What is installed on this computer. Read-only and only when asked; it starts no program.
    /// Needs a Tokio runtime, because the search runs on a blocking thread of its own.
    fn environment(
        &self,
    ) -> impl Future<Output = Result<EnvironmentView, AppError>> + Send + 'static;
    fn acknowledge_pending_summary(
        &self,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static;
    fn retry_runtime(&self) -> impl Future<Output = Result<(), AppError>> + Send + 'static;
    /// Validates the workspace folder of a session in the most recent dashboard view or
    /// drawer. The shell opens the returned directory; the UI never sends or sees a path.
    fn workspace_folder(
        &self,
        session: SessionRef,
    ) -> impl Future<Output = Result<LocalDirectory, AppError>> + Send + 'static;
    /// Looks up a session in the most recent dashboard view or drawer for [`SessionOpener`],
    /// which works outside the service because it waits for other programs.
    fn session_target(
        &self,
        session: SessionRef,
    ) -> impl Future<Output = Result<SessionTarget, AppError>> + Send + 'static;
    /// Stored approvals and the provider configurations discovered on this computer.
    fn trust(&self) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static;
    /// Starts a read-only connection check of one discovered configuration.
    fn check_trust(
        &self,
        configuration: ConfigurationRef,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static;
    /// Stores the user's approval. Needs a recent verified check of the same configuration.
    fn approve_trust(
        &self,
        approval: TrustApproval,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static;
    /// Removes a stored approval, valid or not.
    fn revoke_trust(
        &self,
        configuration: ConfigurationRef,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static;
    /// Prepares a change to a provider's settings file and says what it would do. Writes
    /// nothing; a newer plan replaces an unconfirmed one.
    fn plan_setup(
        &self,
        configuration: ConfigurationRef,
        kind: SetupKind,
    ) -> impl Future<Output = Result<SetupPlanView, AppError>> + Send + 'static;
    /// Applies exactly the plan the user confirmed, then checks the connection again. Stored
    /// approvals do not change.
    fn apply_setup(
        &self,
        plan_id: u32,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static;
    /// Lets the VS Codes the user agreed to install Klauvie's extension from the package that
    /// came with Klauvie. `Ok` only when it is there afterwards. Can take over a minute.
    fn install_bridge(
        &self,
        editors: Vec<EditorView>,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static;
    /// Whether an open VS Code window answers through that extension right now.
    fn bridge_connected(&self) -> impl Future<Output = Result<bool, AppError>> + Send + 'static;
}

type Reply<T> = oneshot::Sender<Result<T, AppError>>;

enum Request {
    Dashboard(Reply<DashboardView>),
    SelectProvider(ProviderFilter, Reply<DashboardView>),
    ShowMoreSessions(SectionKind, Reply<DashboardView>),
    SessionNotifications(
        SessionRef,
        Option<NotificationList>,
        Reply<SessionNotificationsView>,
    ),
    Health(Reply<HealthView>),
    Center(CenterQuery, Reply<CenterView>),
    Change(NotificationChange, Reply<ChangeOutcome>),
    MarkRead(Receipt, Reply<MutationOutcome>),
    Dismiss(Receipt, Reply<MutationOutcome>),
    Rename(SessionRef, Option<String>, Reply<MutationOutcome>),
    Hide(SessionRef, Reply<MutationOutcome>),
    Forget(ForgetTarget, Reply<ChangeOutcome>),
    Retention(Reply<Retention>),
    SetRetention(Retention, Reply<()>),
    Usage(Reply<UsageView>),
    SetUsageNotices(bool, Reply<()>),
    SetClaudeLimits(bool, Reply<TrustView>),
    Onboarding(Reply<OnboardingView>),
    ChangeOnboarding(OnboardingChange, Reply<OnboardingView>),
    KnownProjects(Reply<Vec<String>>),
    AcknowledgePendingSummary(Reply<()>),
    Retry(Reply<()>),
    WorkspaceFolder(SessionRef, Reply<LocalDirectory>),
    SessionTarget(SessionRef, Reply<SessionTarget>),
    Trust(Reply<TrustView>),
    CheckTrust(ConfigurationRef, Reply<TrustView>),
    ApproveTrust(TrustApproval, Reply<TrustView>),
    RevokeTrust(ConfigurationRef, Reply<TrustView>),
    PlanSetup(ConfigurationRef, SetupKind, Reply<SetupPlanView>),
    ApplySetup(u32, Reply<TrustView>),
    PopupCurrent(Reply<Option<PopupView>>),
    PopupOpen(PopupId, Reply<()>),
    PopupGo(PopupId, Reply<SessionTarget>),
    PopupWent(PopupId, bool, Reply<()>),
    PopupClose(PopupId, Reply<()>),
    PopupHold(PopupId, bool, Reply<()>),
    PopupSuppress(bool, Reply<()>),
}

struct Envelope {
    request: Request,
    deadline: Instant,
}

impl Envelope {
    fn reject(self, error: AppError) {
        fn answer<T>(reply: Reply<T>, error: AppError) {
            // The caller may have stopped waiting; nothing else needs the answer.
            let _ = reply.send(Err(error));
        }
        match self.request {
            Request::Dashboard(reply)
            | Request::SelectProvider(_, reply)
            | Request::ShowMoreSessions(_, reply) => answer(reply, error),
            Request::SessionNotifications(_, _, reply) => answer(reply, error),
            Request::Health(reply) => answer(reply, error),
            Request::Center(_, reply) => answer(reply, error),
            Request::Change(_, reply) => answer(reply, error),
            Request::MarkRead(_, reply) | Request::Dismiss(_, reply) => answer(reply, error),
            Request::Rename(_, _, reply) | Request::Hide(_, reply) => answer(reply, error),
            Request::Forget(_, reply) => answer(reply, error),
            Request::Retention(reply) => answer(reply, error),
            Request::Usage(reply) => answer(reply, error),
            Request::Onboarding(reply) | Request::ChangeOnboarding(_, reply) => {
                answer(reply, error);
            }
            Request::KnownProjects(reply) => answer(reply, error),
            Request::SetRetention(_, reply)
            | Request::SetUsageNotices(_, reply)
            | Request::AcknowledgePendingSummary(reply)
            | Request::Retry(reply)
            | Request::PopupOpen(_, reply)
            | Request::PopupWent(_, _, reply)
            | Request::PopupClose(_, reply)
            | Request::PopupHold(_, _, reply)
            | Request::PopupSuppress(_, reply) => answer(reply, error),
            Request::PopupCurrent(reply) => answer(reply, error),
            Request::WorkspaceFolder(_, reply) => answer(reply, error),
            Request::SessionTarget(_, reply) | Request::PopupGo(_, reply) => answer(reply, error),
            Request::Trust(reply)
            | Request::SetClaudeLimits(_, reply)
            | Request::CheckTrust(_, reply)
            | Request::ApproveTrust(_, reply)
            | Request::RevokeTrust(_, reply)
            | Request::ApplySetup(_, reply) => answer(reply, error),
            Request::PlanSetup(_, _, reply) => answer(reply, error),
        }
    }
}

struct Report {
    receiver: std_mpsc::Receiver<ShutdownReport>,
    outcome: Option<ShutdownReport>,
}

pub struct RuntimeService {
    requests: mpsc::Sender<Envelope>,
    accepting: AtomicBool,
    stop: watch::Sender<bool>,
    config: ServiceConfig,
    scans: Scans,
    bridge_setup: BridgeSetup,
    report: Mutex<Report>,
    actor: Mutex<Option<JoinHandle<()>>>,
}

impl RuntimeService {
    /// Starts the actor thread. `launch` runs on that thread now and again on a manual retry
    /// while no host is running. `on_change` receives coalesced data revisions.
    pub fn spawn<L, C>(launch: L, config: ServiceConfig, on_change: C) -> io::Result<Self>
    where
        L: FnMut() -> Result<Launch, RuntimeError> + Send + 'static,
        C: Fn(Revision) + Send + 'static,
    {
        Self::start(launch, config, Box::new(on_change), None)
    }

    /// Like `spawn`, and the actor also turns verified live notifications into desktop
    /// popups. `on_popup` receives the complete popup state whenever it changes. Without
    /// this the live notification queue is not read at all.
    pub fn spawn_with_popups<L, C, P>(
        launch: L,
        config: ServiceConfig,
        on_change: C,
        on_popup: P,
    ) -> io::Result<Self>
    where
        L: FnMut() -> Result<Launch, RuntimeError> + Send + 'static,
        C: Fn(Revision) + Send + 'static,
        P: Fn(PopupEvent) + Send + 'static,
    {
        Self::start(
            launch,
            config,
            Box::new(on_change),
            Some(Box::new(on_popup)),
        )
    }

    fn start<L>(
        launch: L,
        config: ServiceConfig,
        on_change: ChangeFn,
        on_popup: Option<PopupFn>,
    ) -> io::Result<Self>
    where
        L: FnMut() -> Result<Launch, RuntimeError> + Send + 'static,
    {
        let (requests, queue) = mpsc::channel(QUEUE_CAPACITY);
        let (stop, stop_signal) = watch::channel(false);
        let (report_sender, receiver) = std_mpsc::channel();
        let actor = thread::Builder::new()
            .name("klauvie-runtime-service".into())
            .spawn(move || {
                let report = match tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                {
                    Ok(runtime) => runtime.block_on(
                        Actor::new(Box::new(launch), config, on_change, on_popup)
                            .run(queue, stop_signal),
                    ),
                    Err(_) => ShutdownReport::Failed,
                };
                let _ = report_sender.send(report);
            })?;
        Ok(Self {
            requests,
            accepting: AtomicBool::new(true),
            stop,
            config,
            scans: Scans::default(),
            bridge_setup: BridgeSetup::default(),
            report: Mutex::new(Report {
                receiver,
                outcome: None,
            }),
            actor: Mutex::new(Some(actor)),
        })
    }

    /// The popup showing now, or None.
    pub fn popup_current(
        &self,
    ) -> impl Future<Output = Result<Option<PopupView>, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::PopupCurrent)
    }

    /// The user opens the visible popup. It closes and that notification is marked read.
    pub fn popup_open(
        &self,
        id: PopupId,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::PopupOpen(id, reply)
        })
    }

    /// The user wants the session of the visible popup. The popup waits until `popup_went`.
    pub fn popup_go(
        &self,
        id: PopupId,
    ) -> impl Future<Output = Result<SessionTarget, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::PopupGo(id, reply)
        })
    }

    /// Whether the session of `popup_go` was shown. Only then is the notification marked read.
    pub fn popup_went(
        &self,
        id: PopupId,
        shown: bool,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::PopupWent(id, shown, reply)
        })
    }

    /// The user closes a popup. The notification stays unread.
    pub fn popup_close(
        &self,
        id: PopupId,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::PopupClose(id, reply)
        })
    }

    /// The main window is open (`suppressed`): no popup shows, the waiting ones are dropped and
    /// nothing replays when it closes. Notifications themselves are untouched.
    pub fn popup_suppress(
        &self,
        suppressed: bool,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::PopupSuppress(suppressed, reply)
        })
    }

    /// The pointer is on a popup (`held`, renewed while it moves) or left it.
    pub fn popup_hold(
        &self,
        id: PopupId,
        held: bool,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::PopupHold(id, held, reply)
        })
    }

    /// Stops accepting requests, answers queued ones with `ShuttingDown`, then shuts the host
    /// down on the actor thread. Waits at most `wait`. Safe to call more than once.
    pub fn shutdown(&self, wait: Duration) -> ShutdownReport {
        self.accepting.store(false, Ordering::Release);
        self.stop.send_replace(true);
        let mut report = self.report.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(outcome) = report.outcome {
            return outcome;
        }
        let outcome = match report.receiver.recv_timeout(wait) {
            Ok(outcome) => outcome,
            Err(std_mpsc::RecvTimeoutError::Timeout) => return ShutdownReport::TimedOut,
            Err(std_mpsc::RecvTimeoutError::Disconnected) => ShutdownReport::Failed,
        };
        report.outcome = Some(outcome);
        // The actor sends its report as its last step, so joining does not block for long.
        if let Some(actor) = self
            .actor
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = actor.join();
        }
        outcome
    }

    fn send<T: Send + 'static>(
        &self,
        timeout: Duration,
        request: impl FnOnce(Reply<T>) -> Request,
    ) -> impl Future<Output = Result<T, AppError>> + Send + 'static {
        let (reply, response) = oneshot::channel();
        let queued = if self.accepting.load(Ordering::Acquire) {
            self.requests
                .try_send(Envelope {
                    request: request(reply),
                    deadline: Instant::now() + timeout,
                })
                .map_err(|error| match error {
                    mpsc::error::TrySendError::Full(_) => AppError::Busy,
                    mpsc::error::TrySendError::Closed(_) => AppError::ShuttingDown,
                })
        } else {
            Err(AppError::ShuttingDown)
        };
        async move {
            queued?;
            // A dropped reply means the actor stopped before answering.
            response.await.unwrap_or(Err(AppError::ShuttingDown))
        }
    }
}

impl DashboardBackend for RuntimeService {
    fn dashboard(&self) -> impl Future<Output = Result<DashboardView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::Dashboard)
    }

    fn select_provider(
        &self,
        provider: ProviderFilter,
    ) -> impl Future<Output = Result<DashboardView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::SelectProvider(provider, reply)
        })
    }

    fn show_more_sessions(
        &self,
        section: SectionKind,
    ) -> impl Future<Output = Result<DashboardView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::ShowMoreSessions(section, reply)
        })
    }

    fn session_notifications(
        &self,
        session: SessionRef,
    ) -> impl Future<Output = Result<SessionNotificationsView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::SessionNotifications(session, None, reply)
        })
    }

    fn show_more_notifications(
        &self,
        session: SessionRef,
        list: NotificationList,
    ) -> impl Future<Output = Result<SessionNotificationsView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::SessionNotifications(session, Some(list), reply)
        })
    }

    fn health(&self) -> impl Future<Output = Result<HealthView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::Health)
    }

    fn notification_center(
        &self,
        query: CenterQuery,
    ) -> impl Future<Output = Result<CenterView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::Center(query, reply)
        })
    }

    fn change_notifications(
        &self,
        change: NotificationChange,
    ) -> impl Future<Output = Result<ChangeOutcome, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::Change(change, reply)
        })
    }

    fn mark_read(
        &self,
        receipt: Receipt,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::MarkRead(receipt, reply)
        })
    }

    fn dismiss(
        &self,
        receipt: Receipt,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::Dismiss(receipt, reply)
        })
    }

    fn rename_session(
        &self,
        session: SessionRef,
        name: Option<String>,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::Rename(session, name, reply)
        })
    }

    fn hide_session(
        &self,
        session: SessionRef,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::Hide(session, reply)
        })
    }

    fn forget_sessions(
        &self,
        target: ForgetTarget,
    ) -> impl Future<Output = Result<ChangeOutcome, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::Forget(target, reply)
        })
    }

    fn retention(&self) -> impl Future<Output = Result<Retention, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::Retention)
    }

    fn set_retention(
        &self,
        retention: Retention,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::SetRetention(retention, reply)
        })
    }

    fn usage(&self) -> impl Future<Output = Result<UsageView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::Usage)
    }

    fn set_usage_notices(
        &self,
        enabled: bool,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::SetUsageNotices(enabled, reply)
        })
    }

    fn set_claude_limits(
        &self,
        enabled: bool,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::SetClaudeLimits(enabled, reply)
        })
    }

    fn onboarding(
        &self,
    ) -> impl Future<Output = Result<OnboardingView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::Onboarding)
    }

    fn change_onboarding(
        &self,
        change: OnboardingChange,
    ) -> impl Future<Output = Result<OnboardingView, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::ChangeOnboarding(change, reply)
        })
    }

    fn environment(
        &self,
    ) -> impl Future<Output = Result<EnvironmentView, AppError>> + Send + 'static {
        let projects = self.send(self.config.read_timeout, Request::KnownProjects);
        let (scans, limit) = (self.scans.clone(), self.config.maintenance_timeout);
        async move {
            let projects = projects.await?;
            scans.run(limit, move || environment::scan(&projects)).await
        }
    }

    fn acknowledge_pending_summary(
        &self,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::AcknowledgePendingSummary)
    }

    fn retry_runtime(&self) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, Request::Retry)
    }

    fn workspace_folder(
        &self,
        session: SessionRef,
    ) -> impl Future<Output = Result<LocalDirectory, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::WorkspaceFolder(session, reply)
        })
    }

    fn session_target(
        &self,
        session: SessionRef,
    ) -> impl Future<Output = Result<SessionTarget, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, |reply| {
            Request::SessionTarget(session, reply)
        })
    }

    fn trust(&self) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::Trust)
    }

    fn check_trust(
        &self,
        configuration: ConfigurationRef,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::CheckTrust(configuration, reply)
        })
    }

    fn approve_trust(
        &self,
        approval: TrustApproval,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::ApproveTrust(approval, reply)
        })
    }

    fn revoke_trust(
        &self,
        configuration: ConfigurationRef,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::RevokeTrust(configuration, reply)
        })
    }

    fn plan_setup(
        &self,
        configuration: ConfigurationRef,
        kind: SetupKind,
    ) -> impl Future<Output = Result<SetupPlanView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, move |reply| {
            Request::PlanSetup(configuration, kind, reply)
        })
    }

    fn apply_setup(
        &self,
        plan_id: u32,
    ) -> impl Future<Output = Result<TrustView, AppError>> + Send + 'static {
        let limit = self.config.maintenance_timeout;
        let applied = self.send(limit, move |reply| Request::ApplySetup(plan_id, reply));
        let scans = self.scans.clone();
        async move {
            let result = applied.await;
            // Even a failed answer may come after the file has changed.
            scans.forget(limit).await;
            result
        }
    }

    fn install_bridge(
        &self,
        editors: Vec<EditorView>,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        let editors = editors.into_iter().map(mapping::editor).collect();
        let installed = self.bridge_setup.clone().install(editors);
        let (scans, limit) = (self.scans.clone(), self.config.maintenance_timeout);
        async move {
            let result = installed.await;
            // One of two VS Codes may have the extension although the other one refused.
            scans.forget(limit).await;
            result
        }
    }

    fn bridge_connected(&self) -> impl Future<Output = Result<bool, AppError>> + Send + 'static {
        bridge_setup::connected()
    }
}

impl Drop for RuntimeService {
    /// Requests shutdown without waiting. The host's own drop does not block either.
    fn drop(&mut self) {
        self.accepting.store(false, Ordering::Release);
        self.stop.send_replace(true);
    }
}

type LaunchFn = Box<dyn FnMut() -> Result<Launch, RuntimeError> + Send>;
type ChangeFn = Box<dyn Fn(Revision) + Send>;
type PopupFn = Box<dyn Fn(PopupEvent) + Send>;

enum Event {
    Stop,
    Request(Envelope),
    RevisionChanged(bool),
    Flush,
    PopupWake,
    CodexDue,
    CodexDone(Result<CodexReading, ProviderReadError>),
    ClaudeLimitsDue,
    ClaudeLimitsDone(Result<Result<UsageReport, NoLimits>, ProviderReadError>),
    ClaudeTitlesDue,
    ClaudeTitlesDone(Vec<(SessionKey, SessionTitle)>),
}

struct Actor {
    launch: LaunchFn,
    on_change: ChangeFn,
    /// None unless the shell asked for popups (`spawn_with_popups`).
    popups: Option<popups::Popups>,
    config: ServiceConfig,
    host: Option<Box<RuntimeHost>>,
    /// Why no host is running: `AlreadyRunning` or `RuntimeUnavailable`.
    unavailable: AppError,
    revisions: Option<watch::Receiver<u64>>,
    /// Added to host revisions so the UI's revision keeps rising across a relaunch.
    revision_offset: u64,
    last_revision: u64,
    last_emitted: u64,
    /// Held until the UI acknowledges it, so a reload or race cannot lose it.
    pending: Option<SilentPendingSummary>,
    /// Receipts in the most recent dashboard view.
    view_receipts: HashSet<i64>,
    /// Receipts in the most recent drawer view. Mutations accept receipts of either set.
    drawer_receipts: HashSet<i64>,
    /// Receipts in the most recent notification centre read.
    center_receipts: HashSet<i64>,
    /// Sessions of those notifications, as stored, with their project folder. They can be older
    /// than every session the dashboard lists, so they are known for "Go to session" only.
    center_sessions: HashMap<SessionKey, Option<String>>,
    /// The newest receipt any centre read considered. A change on a filter cannot go past it.
    center_through: i64,
    provider: Option<Provider>,
    /// How many sessions each section lists. Kept across views, so a refresh after a data
    /// change reads the same amount from the top of each section: a view never pages over
    /// shifting rows and never misses one.
    windows: Sections<u32>,
    drawer: Option<Drawer>,
    /// Raw workspace values of the sessions in the most recent view and drawer. Untrusted.
    workspaces: HashMap<SessionKey, Option<String>>,
    /// The sessions of the most recent view in the order they are shown.
    in_view: Vec<SessionKey>,
    /// When each session's folder was last requested, for `FOLDER_INTERVAL`.
    folder_requests: HashMap<SessionKey, Instant>,
    checks: TrustChecks,
    setup: Setup,
    codex: codex::Codex,
    claude_limits: claude_limits::ClaudeLimits,
    claude_titles: titles::ClaudeTitles,
    /// The first setup was opened or changed in this run, so it is not an abandoned one.
    onboarding_continued: bool,
}

/// The session whose drawer was read last and the size of its two lists.
struct Drawer {
    session: SessionKey,
    active: u32,
    dismissed: u32,
}

impl Actor {
    fn new(
        launch: LaunchFn,
        config: ServiceConfig,
        on_change: ChangeFn,
        on_popup: Option<PopupFn>,
    ) -> Self {
        Self {
            launch,
            on_change,
            popups: on_popup.map(popups::Popups::new),
            config,
            host: None,
            unavailable: AppError::RuntimeUnavailable,
            revisions: None,
            revision_offset: 0,
            last_revision: 0,
            last_emitted: 0,
            pending: None,
            view_receipts: HashSet::new(),
            drawer_receipts: HashSet::new(),
            center_receipts: HashSet::new(),
            center_sessions: HashMap::new(),
            center_through: 0,
            provider: None,
            windows: initial_windows(),
            drawer: None,
            workspaces: HashMap::new(),
            in_view: Vec::new(),
            folder_requests: HashMap::new(),
            checks: TrustChecks::default(),
            setup: Setup::default(),
            codex: codex::Codex::default(),
            claude_limits: claude_limits::ClaudeLimits::default(),
            claude_titles: titles::ClaudeTitles::default(),
            onboarding_continued: false,
        }
    }

    async fn run(
        mut self,
        mut queue: mpsc::Receiver<Envelope>,
        mut stop: watch::Receiver<bool>,
    ) -> ShutdownReport {
        self.launch_host();
        let mut backlog = VecDeque::new();
        let mut flush_at: Option<tokio::time::Instant> = None;
        // Why a provider has no limits is part of what the UI shows, but storage knows nothing
        // of it: a change counts as a revision of its own.
        let mut told_problems = self.limits_problems();
        loop {
            if *stop.borrow() {
                break;
            }
            if self.limits_problems() != told_problems {
                told_problems = self.limits_problems();
                self.revision_offset = self.revision_offset.saturating_add(1);
                flush_at.get_or_insert_with(|| {
                    tokio::time::Instant::now() + self.config.revision_debounce
                });
            }
            let popup_at = self.popup_wake();
            let codex_at = self.codex.limits.wake();
            let claude_at = self.claude_limits.wake();
            let titles_at = self.claude_titles.wake();
            let event = match backlog.pop_front() {
                Some(envelope) => Event::Request(envelope),
                None => {
                    tokio::select! {
                        biased;
                        _ = stop.changed() => Event::Stop,
                        () = sleep_until(flush_at) => Event::Flush,
                        () = sleep_until(popup_at) => Event::PopupWake,
                        outcome = self.codex.limits.finished() => Event::CodexDone(outcome),
                        () = sleep_until(codex_at) => Event::CodexDue,
                        outcome = self.claude_limits.finished() => Event::ClaudeLimitsDone(outcome),
                        () = sleep_until(claude_at) => Event::ClaudeLimitsDue,
                        titles = self.claude_titles.finished() => Event::ClaudeTitlesDone(titles),
                        () = sleep_until(titles_at) => Event::ClaudeTitlesDue,
                        changed = revision_changed(self.revisions.as_mut()) => {
                            Event::RevisionChanged(changed)
                        }
                        envelope = queue.recv() => envelope.map_or(Event::Stop, Event::Request),
                    }
                }
            };
            match event {
                Event::Stop => break,
                Event::Flush => {
                    flush_at = None;
                    self.emit_revision();
                    self.codex_observe();
                    self.claude_limits_observe();
                    self.claude_titles_observe();
                    if interruptible(&mut stop, self.sync_popups()).await.is_none() {
                        break;
                    }
                }
                Event::PopupWake => self.popup_tick(),
                Event::CodexDue => self.codex_start(),
                Event::CodexDone(outcome) => self.codex_done(outcome),
                Event::ClaudeLimitsDue => self.claude_limits_start(),
                Event::ClaudeLimitsDone(outcome) => self.claude_limits_done(outcome),
                Event::ClaudeTitlesDue => self.claude_titles_start(),
                Event::ClaudeTitlesDone(titles) => self.claude_titles_done(titles),
                Event::RevisionChanged(true) => {
                    flush_at.get_or_insert_with(|| {
                        tokio::time::Instant::now() + self.config.revision_debounce
                    });
                }
                // The host dropped its sender; stop polling a closed channel.
                Event::RevisionChanged(false) => self.revisions = None,
                Event::Request(envelope) => {
                    if Instant::now() >= envelope.deadline {
                        envelope.reject(AppError::Timeout);
                        continue;
                    }
                    let handled =
                        interruptible(&mut stop, self.handle(envelope, &mut backlog, &mut queue))
                            .await;
                    if handled.is_none() {
                        break;
                    }
                }
            }
        }
        self.stop(queue, backlog)
    }

    fn limits_problems(&self) -> [Option<limits::LimitsProblem>; 2] {
        [self.codex.limits.problem, self.claude_limits.problem]
    }

    async fn handle(
        &mut self,
        envelope: Envelope,
        backlog: &mut VecDeque<Envelope>,
        queue: &mut mpsc::Receiver<Envelope>,
    ) {
        let deadline = envelope.deadline;
        match envelope.request {
            Request::Dashboard(reply) => {
                let waiters = coalesce_dashboard((deadline, reply), backlog, queue);
                let latest = waiters.iter().map(|(at, _)| *at).max().unwrap_or(deadline);
                answer_by_deadline(waiters, self.dashboard(latest)).await;
            }
            Request::SelectProvider(filter, reply) => {
                let provider = mapping::provider(filter);
                if provider != self.provider {
                    self.provider = provider;
                    self.windows = initial_windows();
                }
                let _ = reply.send(self.dashboard(deadline).await);
            }
            Request::ShowMoreSessions(kind, reply) => {
                let window = self.windows.get_mut(mapping::section(kind));
                *window = section_window(kind).grow(*window);
                let _ = reply.send(self.dashboard(deadline).await);
            }
            Request::SessionNotifications(session, grow, reply) => {
                let _ = reply.send(self.session_notifications(&session, grow, deadline).await);
            }
            Request::Health(reply) => {
                let result = self
                    .host
                    .as_ref()
                    .map(|host| mapping::health_view(&host.health()))
                    .ok_or(self.unavailable);
                let _ = reply.send(result);
            }
            Request::Center(query, reply) => {
                let _ = reply.send(self.center(&query, deadline).await);
            }
            Request::Change(change, reply) => {
                let _ = reply.send(self.change_notifications(&change, deadline).await);
            }
            Request::MarkRead(receipt, reply) => {
                let _ = reply.send(self.mutate(receipt, false, deadline).await);
            }
            Request::Dismiss(receipt, reply) => {
                let _ = reply.send(self.mutate(receipt, true, deadline).await);
            }
            Request::Rename(session, name, reply) => {
                let _ = reply.send(self.rename(&session, name.as_deref(), deadline).await);
            }
            Request::Hide(session, reply) => {
                let _ = reply.send(self.hide(&session, deadline).await);
            }
            Request::Forget(target, reply) => {
                let _ = reply.send(self.forget(&target, deadline).await);
            }
            Request::Retention(reply) => {
                let _ = reply.send(self.retention(None, deadline).await);
            }
            Request::SetRetention(retention, reply) => {
                let result = self.retention(Some(retention), deadline).await;
                let _ = reply.send(result.map(|_| ()));
            }
            Request::Usage(reply) => {
                let _ = reply.send(self.usage(deadline).await);
            }
            Request::SetUsageNotices(enabled, reply) => {
                let _ = reply.send(self.set_usage_notices(enabled, deadline).await);
            }
            Request::SetClaudeLimits(enabled, reply) => {
                let _ = reply.send(self.set_claude_limits(enabled, deadline).await);
            }
            Request::Onboarding(reply) => {
                let _ = reply.send(self.onboarding(deadline).await);
            }
            Request::ChangeOnboarding(change, reply) => {
                let _ = reply.send(self.change_onboarding(change, deadline).await);
            }
            Request::KnownProjects(reply) => {
                let _ = reply.send(Ok(self.known_projects()));
            }
            Request::AcknowledgePendingSummary(reply) => {
                self.pending = None;
                let _ = reply.send(Ok(()));
            }
            Request::Retry(reply) => {
                let _ = reply.send(self.retry());
            }
            Request::WorkspaceFolder(session, reply) => {
                let _ = reply.send(self.workspace_folder(&session));
            }
            Request::SessionTarget(session, reply) => {
                let _ = reply.send(self.session_target(&session));
            }
            Request::Trust(reply) => {
                let discovered = self.discovered();
                self.verify_due(&discovered.configurations);
                let _ = reply.send(self.trust_view(&discovered));
            }
            Request::CheckTrust(configuration, reply) => {
                let _ = reply.send(self.check_trust(&configuration));
            }
            Request::ApproveTrust(approval, reply) => {
                let _ = reply.send(self.approve_trust(approval, deadline).await);
            }
            Request::RevokeTrust(configuration, reply) => {
                let _ = reply.send(self.revoke_trust(&configuration, deadline).await);
            }
            Request::PlanSetup(configuration, kind, reply) => {
                let _ = reply.send(self.plan_setup(&configuration, kind));
            }
            Request::ApplySetup(plan_id, reply) => {
                let _ = reply.send(self.apply_setup(plan_id, deadline).await);
            }
            Request::PopupCurrent(reply) => {
                let _ = reply.send(Ok(self.popup_current()));
            }
            Request::PopupOpen(id, reply) => {
                let _ = reply.send(self.popup_open(id, deadline).await);
            }
            Request::PopupGo(id, reply) => {
                let _ = reply.send(self.popup_go(id));
            }
            Request::PopupWent(id, shown, reply) => {
                let _ = reply.send(self.popup_went(id, shown, deadline).await);
            }
            Request::PopupClose(id, reply) => {
                self.popup_close(id);
                let _ = reply.send(Ok(()));
            }
            Request::PopupHold(id, held, reply) => {
                self.popup_hold(id, held);
                let _ = reply.send(Ok(()));
            }
            Request::PopupSuppress(suppressed, reply) => {
                self.popup_suppress(suppressed);
                let _ = reply.send(Ok(()));
            }
        }
    }

    fn launch_host(&mut self) {
        match (self.launch)() {
            Ok(Launch::Host(mut host)) => {
                self.revision_offset = self.last_revision.max(self.last_emitted);
                if let Some(summary) = host.take_silent_pending_summary() {
                    self.pending = Some(summary);
                }
                self.revisions = Some(host.subscribe());
                self.host = Some(host);
                // Approvals survive a restart; their connection checks do not. Check the
                // approved configurations again now, silently and read-only.
                let discovered = self.discovered();
                self.verify_due(&discovered.configurations);
                self.codex_approval_changed(true);
                self.claude_limits_changed(true);
                self.claude_titles_observe();
            }
            Ok(Launch::FocusExistingInstance) => self.unavailable = AppError::AlreadyRunning,
            Err(_) => self.unavailable = AppError::RuntimeUnavailable,
        }
    }

    fn retry(&mut self) -> Result<(), AppError> {
        let Some(host) = self.host.as_mut() else {
            self.launch_host();
            return if self.host.is_some() {
                Ok(())
            } else {
                Err(self.unavailable)
            };
        };
        let result = host.retry().map_err(AppError::from);
        if let Some(summary) = host.take_silent_pending_summary() {
            self.pending = Some(summary);
        }
        result
    }

    fn revision(&mut self, host_revision: u64) -> Revision {
        let revision = self.revision_offset.saturating_add(host_revision);
        self.last_revision = self.last_revision.max(revision);
        Revision(revision)
    }

    fn emit_revision(&mut self) {
        let Some(host_revision) = self.revisions.as_mut().map(|rx| *rx.borrow_and_update()) else {
            return;
        };
        let Revision(revision) = self.revision(host_revision);
        if revision > self.last_emitted {
            self.last_emitted = revision;
            (self.on_change)(Revision(revision));
        }
    }

    /// Every "show more" reads the whole overview again, so all lists stay at one revision.
    async fn dashboard(&mut self, deadline: Instant) -> Result<DashboardView, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let (provider, windows) = (self.provider, self.windows);
        let overview =
            until_deadline(deadline, || host.dashboard_overview(provider, windows)).await?;
        let health = host.health();
        let revision = self.revision(overview.revision);
        let can_grow = windows.map(|section, window| window < policy(section).max);
        let view = mapping::dashboard_view(revision, overview, &health, self.pending, can_grow)?;
        self.view_receipts = view
            .notifications
            .iter()
            .map(|item| item.receipt.get())
            .collect();
        let sections = &view.sections;
        let mut workspaces = HashMap::new();
        let mut in_view = Vec::new();
        for section in [
            &sections.waiting,
            &sections.review,
            &sections.activity,
            &sections.last_known,
            &sections.other,
        ] {
            for session in &section.sessions {
                let key = mapping::session_key(&SessionRef {
                    provider: session.provider,
                    session_id: session.session_id.clone(),
                })?;
                in_view.push(key.clone());
                workspaces.insert(key, session.workspace.clone());
            }
        }
        // The drawer's session stays openable while its drawer is shown.
        if let Some(drawer) = &self.drawer
            && let Some(workspace) = self.workspaces.get(&drawer.session)
        {
            workspaces
                .entry(drawer.session.clone())
                .or_insert_with(|| workspace.clone());
        }
        self.workspaces = workspaces;
        self.in_view = in_view;
        Ok(view)
    }

    async fn session_notifications(
        &mut self,
        session: &SessionRef,
        grow: Option<NotificationList>,
        deadline: Instant,
    ) -> Result<SessionNotificationsView, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let key = mapping::session_key(session)?;
        let (mut active, mut dismissed) = match &self.drawer {
            Some(drawer) if drawer.session == key => (drawer.active, drawer.dismissed),
            _ => (DRAWER_WINDOW.start, DRAWER_WINDOW.start),
        };
        match grow {
            Some(NotificationList::Active) => active = DRAWER_WINDOW.grow(active),
            Some(NotificationList::Dismissed) => dismissed = DRAWER_WINDOW.grow(dismissed),
            None => {}
        }
        let drawer = until_deadline(deadline, || {
            host.session_notifications(key.clone(), active, dismissed)
        })
        .await?;
        let revision = self.revision(drawer.revision);
        let view = mapping::session_notifications_view(
            revision,
            &key,
            drawer,
            (active < DRAWER_WINDOW.max, dismissed < DRAWER_WINDOW.max),
        )?;
        self.drawer_receipts = view
            .active
            .iter()
            .chain(&view.dismissed)
            .map(|item| item.receipt.get())
            .collect();
        if let Some(session) = &view.session {
            self.workspaces
                .insert(key.clone(), session.workspace.clone());
        }
        self.drawer = Some(Drawer {
            session: key,
            active,
            dismissed,
        });
        Ok(view)
    }

    async fn mutate(
        &mut self,
        receipt: Receipt,
        dismiss: bool,
        deadline: Instant,
    ) -> Result<MutationOutcome, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let receipt_known = |receipts: &HashSet<i64>| receipts.contains(&receipt.get());
        if !receipt_known(&self.view_receipts)
            && !receipt_known(&self.drawer_receipts)
            && !receipt_known(&self.center_receipts)
        {
            return Err(AppError::NotFound);
        }
        // The time comes from this process, never from the UI.
        let at = SystemTime::now();
        let receipt = receipt.get();
        let result = until_deadline(deadline, || {
            host.maintenance(if dismiss {
                MaintenanceAction::Dismiss { receipt, at }
            } else {
                MaintenanceAction::MarkRead { receipt, at }
            })
        })
        .await?;
        match result {
            MaintenanceResult::NotificationChanged(changed) => Ok(MutationOutcome { changed }),
            _ => Err(AppError::Internal),
        }
    }

    /// Blank text removes the name. Only a session the UI was shown can be renamed.
    async fn rename(
        &mut self,
        session: &SessionRef,
        name: Option<&str>,
        deadline: Instant,
    ) -> Result<MutationOutcome, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let session = mapping::session_key(session)?;
        let name = match name.map(str::trim).filter(|name| !name.is_empty()) {
            None => None,
            Some(name) => Some(SessionName::new(name).ok_or(AppError::InvalidInput {
                field: InputField::Name,
            })?),
        };
        if !self.workspaces.contains_key(&session) {
            return Err(AppError::NotFound);
        }
        let result = until_deadline(deadline, || {
            host.maintenance(MaintenanceAction::RenameSession {
                session: session.clone(),
                name: name.clone(),
            })
        })
        .await?;
        match result {
            MaintenanceResult::SessionRenamed(changed) => Ok(MutationOutcome { changed }),
            _ => Err(AppError::Internal),
        }
    }

    /// Reads the stored retention, or stores `set` first and answers with it.
    async fn retention(
        &mut self,
        set: Option<Retention>,
        deadline: Instant,
    ) -> Result<Retention, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let action = match set {
            None => MaintenanceAction::ReadRetention,
            Some(Retention::Seven) => MaintenanceAction::SetRetention(RetentionDays::Seven),
            Some(Retention::Thirty) => MaintenanceAction::SetRetention(RetentionDays::Thirty),
        };
        let result = until_deadline(deadline, || host.maintenance(action.clone())).await?;
        match (set, result) {
            (Some(retention), MaintenanceResult::RetentionSet) => Ok(retention),
            (None, MaintenanceResult::RetentionDays(RetentionDays::Seven)) => Ok(Retention::Seven),
            (None, MaintenanceResult::RetentionDays(RetentionDays::Thirty)) => {
                Ok(Retention::Thirty)
            }
            _ => Err(AppError::Internal),
        }
    }

    async fn usage(&mut self, deadline: Instant) -> Result<UsageView, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let overview = until_deadline(deadline, || host.usage()).await?;
        let revision = self.revision(overview.revision);
        usage::view(revision, &overview, |provider, known| match provider {
            Provider::Claude => self.claude_gap(known),
            Provider::Codex => self.codex.limits.gap(known),
        })
    }

    async fn set_usage_notices(
        &mut self,
        enabled: bool,
        deadline: Instant,
    ) -> Result<(), AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let action = MaintenanceAction::SetUsageNotices(enabled);
        match until_deadline(deadline, || host.maintenance(action.clone())).await? {
            MaintenanceResult::UsageNoticesSet => Ok(()),
            _ => Err(AppError::Internal),
        }
    }

    /// Only a session the UI was shown can be hidden.
    async fn hide(
        &mut self,
        session: &SessionRef,
        deadline: Instant,
    ) -> Result<MutationOutcome, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let session = mapping::session_key(session)?;
        if !self.workspaces.contains_key(&session) {
            return Err(AppError::NotFound);
        }
        let result = until_deadline(deadline, || {
            host.maintenance(MaintenanceAction::HideSession {
                session: session.clone(),
            })
        })
        .await?;
        match result {
            MaintenanceResult::SessionHidden(changed) => Ok(MutationOutcome { changed }),
            _ => Err(AppError::Internal),
        }
    }

    /// Runs in bounded chunks. When the time budget ends after some chunks the outcome says
    /// it is incomplete; what was deleted stays deleted.
    async fn forget(
        &mut self,
        target: &ForgetTarget,
        deadline: Instant,
    ) -> Result<ChangeOutcome, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let mut scope = match target {
            ForgetTarget::Session { session } => {
                let session = mapping::session_key(session)?;
                if !self.workspaces.contains_key(&session) {
                    return Err(AppError::NotFound);
                }
                Some(ForgetScope::Session(session))
            }
            ForgetTarget::History {} => None,
        };
        let mut affected: u64 = 0;
        let mut progressed = false;
        loop {
            let step = until_deadline(deadline, || {
                host.maintenance(MaintenanceAction::Forget(scope.clone()))
            })
            .await;
            match step {
                Ok(MaintenanceResult::Forgotten { scope: next, step }) => {
                    affected += step.removed_sessions.len() as u64;
                    progressed = true;
                    if !step.more {
                        break;
                    }
                    scope = Some(next);
                }
                Ok(_) => return Err(AppError::Internal),
                // Chunks already committed stay committed; say so instead of failing.
                Err(AppError::Timeout) if progressed => {
                    return Ok(ChangeOutcome {
                        affected: mapping::count(affected),
                        complete: false,
                    });
                }
                Err(error) => return Err(error),
            }
        }
        Ok(ChangeOutcome {
            affected: mapping::count(affected),
            complete: true,
        })
    }

    /// One read of the centre: the project list first (to resolve names to workspaces), then
    /// the window, each in its own consistent transaction.
    async fn center(
        &mut self,
        query: &CenterQuery,
        deadline: Instant,
    ) -> Result<CenterView, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        if !(1..=CENTER_MAX).contains(&query.limit) {
            return Err(AppError::InvalidInput {
                field: InputField::Window,
            });
        }
        let projects =
            Projects::new(until_deadline(deadline, || host.notification_projects()).await?);
        let filter = center::filter(&query.filter, &projects, None)?;
        let snapshot = until_deadline(deadline, || {
            host.notification_center(filter.clone(), query.limit)
        })
        .await?;
        let revision = self.revision(snapshot.revision);
        let sessions = snapshot
            .entries
            .iter()
            .map(|entry| {
                let workspace = entry.workspace.as_ref();
                (
                    entry.notification.session.clone(),
                    workspace.map(|workspace| workspace.as_str().to_owned()),
                )
            })
            .collect();
        let view = center::view(revision, snapshot, &projects, query.limit < CENTER_MAX)?;
        self.center_sessions = sessions;
        self.center_receipts = view
            .items
            .iter()
            .map(|item| item.notification.receipt.get())
            .collect();
        if let Some(through) = view.through {
            self.center_through = self.center_through.max(through.get());
        }
        Ok(view)
    }

    /// A named selection is one atomic transaction. A filter runs in atomic chunks that stop at
    /// the receipt of the last read, so notifications that arrive meanwhile are never touched.
    /// When the time budget ends after some chunks the outcome says it is incomplete.
    async fn change_notifications(
        &mut self,
        change: &NotificationChange,
        deadline: Instant,
    ) -> Result<ChangeOutcome, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let selection = || AppError::InvalidInput {
            field: InputField::Selection,
        };
        // The time comes from this process, never from the UI.
        let at = SystemTime::now();
        let action = match change.action {
            ChangeAction::MarkRead => BulkAction::MarkRead(at),
            ChangeAction::MarkUnread => BulkAction::MarkUnread,
            ChangeAction::Dismiss => BulkAction::Dismiss(at),
            ChangeAction::Delete => BulkAction::Delete,
        };
        match &change.target {
            ChangeTarget::Receipts { receipts } => {
                if receipts.is_empty() || receipts.len() > MAX_SELECTION {
                    return Err(selection());
                }
                let mut ids: Vec<i64> = receipts.iter().map(|receipt| receipt.get()).collect();
                ids.sort_unstable();
                ids.dedup();
                // Only receipts this UI was shown. One unknown receipt rejects the whole
                // request before anything changes.
                let known = |id: &i64| {
                    self.view_receipts.contains(id)
                        || self.drawer_receipts.contains(id)
                        || self.center_receipts.contains(id)
                };
                if !ids.iter().all(known) {
                    return Err(AppError::NotFound);
                }
                let outcome = until_deadline(deadline, || {
                    host.change_notifications(action, BulkTarget::Receipts(ids.clone()))
                })
                .await?;
                Ok(ChangeOutcome {
                    affected: mapping::count(outcome.affected),
                    complete: true,
                })
            }
            ChangeTarget::Matching { filter, through } => {
                if through.get() > self.center_through {
                    return Err(selection());
                }
                let projects =
                    Projects::new(until_deadline(deadline, || host.notification_projects()).await?);
                let target =
                    BulkTarget::Matching(center::filter(filter, &projects, Some(*through))?);
                let mut affected: u64 = 0;
                loop {
                    let step = until_deadline(deadline, || {
                        host.change_notifications(action, target.clone())
                    })
                    .await;
                    match step {
                        Ok(outcome) => {
                            affected += outcome.affected;
                            if !outcome.more {
                                break;
                            }
                        }
                        // Chunks already committed stay committed; say so instead of failing.
                        Err(AppError::Timeout) if affected > 0 => {
                            return Ok(ChangeOutcome {
                                affected: mapping::count(affected),
                                complete: false,
                            });
                        }
                        Err(error) => return Err(error),
                    }
                }
                Ok(ChangeOutcome {
                    affected: mapping::count(affected),
                    complete: true,
                })
            }
        }
    }

    fn workspace_folder(&mut self, session: &SessionRef) -> Result<LocalDirectory, AppError> {
        let key = mapping::session_key(session)?;
        let workspace = self.workspaces.get(&key).ok_or(AppError::NotFound)?.clone();
        let now = Instant::now();
        self.folder_requests
            .retain(|_, at| now.duration_since(*at) < FOLDER_INTERVAL);
        if self.folder_requests.contains_key(&key) {
            return Err(AppError::RateLimited);
        }
        self.folder_requests.insert(key, now);
        let workspace = workspace.ok_or(AppError::Folder {
            reason: FolderProblem::NoWorkspace,
        })?;
        local_directory(&workspace).map_err(|reason| AppError::Folder { reason })
    }

    /// Only a session the UI was shown: on the dashboard, in the detail panel, or as the session
    /// of a notification in the centre.
    fn session_target(&self, session: &SessionRef) -> Result<SessionTarget, AppError> {
        let key = mapping::session_key(session)?;
        let workspace = self
            .workspaces
            .get(&key)
            .or_else(|| self.center_sessions.get(&key))
            .ok_or(AppError::NotFound)?
            .clone();
        Ok(self.target(key, workspace))
    }

    fn target(&self, key: SessionKey, workspace: Option<String>) -> SessionTarget {
        SessionTarget {
            codex_home: match key.provider {
                Provider::Codex => self.codex_home(),
                Provider::Claude => None,
            },
            key,
            workspace,
        }
    }

    /// Configurations of the user and of the workspaces in view, in a stable order.
    fn discovered(&self) -> Discovery {
        trust::discover_configurations(self.known_projects().iter().map(String::as_str))
    }

    /// Workspaces to look into for project configurations. Untrusted values.
    fn known_projects(&self) -> Vec<String> {
        let approved = self
            .host
            .as_deref()
            .map(|host| trust::approved_projects(host.panel_trust_status()))
            .unwrap_or_default();
        // Approved projects first, so the discovery limit never drops one.
        let mut seen = BTreeSet::new();
        approved
            .into_iter()
            .chain(self.workspaces.values().flatten().cloned())
            .filter(|workspace| seen.insert(workspace.clone()))
            .collect()
    }

    /// Starts the silent checks of approved and newly heard configurations.
    fn verify_due(&mut self, discovered: &[Configuration]) {
        if let Some(host) = self.host.as_deref() {
            self.checks.verify_due(host, discovered);
        }
    }

    fn trust_view(&mut self, discovered: &Discovery) -> Result<TrustView, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let load_failed = host.health().panel_trust_error.is_some();
        let claude_limits = match (self.config.read_claude_limits, host.reads_claude_limits()) {
            (false, _) => AccountLimitsView::Unavailable,
            (true, false) => AccountLimitsView::Off,
            (true, true) => AccountLimitsView::On,
        };
        trust::view(
            host.panel_trust_status(),
            discovered,
            &mut self.checks,
            claude_limits,
            load_failed,
        )
    }

    fn check_trust(&mut self, reference: &ConfigurationRef) -> Result<TrustView, AppError> {
        let (provider, id) = trust::configuration_id(reference)?;
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let discovered = self.discovered();
        let configuration = trust::find(&discovered.configurations, provider, &id)?;
        self.checks
            .start(host, configuration, &discovered.configurations)?;
        self.trust_view(&discovered)
    }

    async fn approve_trust(
        &mut self,
        approval: TrustApproval,
        deadline: Instant,
    ) -> Result<TrustView, AppError> {
        let (provider, id) = trust::configuration_id(&ConfigurationRef {
            provider: approval.provider,
            configuration_id: approval.configuration_id,
        })?;
        if self.host.is_none() {
            return Err(self.unavailable);
        }
        let discovered = self.discovered();
        let configuration = trust::find(&discovered.configurations, provider, &id)?;
        let report = self
            .checks
            .verified(&configuration)
            .ok_or(AppError::Trust {
                reason: TrustProblem::HealthNotVerified,
            })?;
        let capabilities: Vec<PanelCapability> = approval
            .capabilities
            .into_iter()
            .map(trust::capability)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let host = self.host.as_deref_mut().ok_or(self.unavailable)?;
        // Sent only by the consent dialog's confirm button, after the capabilities were shown.
        let user_approved = true;
        let remaining = deadline.saturating_duration_since(Instant::now());
        tokio::time::timeout(
            remaining,
            host.approve_panel_trust(
                &configuration,
                trust::surface(approval.surface),
                &capabilities,
                report,
                user_approved,
                SystemTime::now(),
            ),
        )
        .await
        .map_err(|_| AppError::Timeout)??;
        self.codex_approval_changed(false);
        if self.claude_limits.problem == Some(limits::LimitsProblem::NotApproved) {
            self.claude_limits_changed(false);
        }
        self.trust_view(&discovered)
    }

    async fn revoke_trust(
        &mut self,
        reference: &ConfigurationRef,
        deadline: Instant,
    ) -> Result<TrustView, AppError> {
        let (provider, id) = trust::configuration_id(reference)?;
        let stored = trust::stored_id(&id)?;
        let host = self.host.as_deref_mut().ok_or(self.unavailable)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let removed = tokio::time::timeout(remaining, host.revoke_panel_trust(provider, &stored))
            .await
            .map_err(|_| AppError::Timeout)??;
        self.checks.forget(provider, &id);
        self.codex_approval_changed(false);
        self.claude_approval_revoked(deadline).await?;
        if !removed {
            return Err(AppError::NotFound);
        }
        let discovered = self.discovered();
        self.trust_view(&discovered)
    }

    fn plan_setup(
        &mut self,
        reference: &ConfigurationRef,
        kind: SetupKind,
    ) -> Result<SetupPlanView, AppError> {
        let (provider, id) = trust::configuration_id(reference)?;
        let discovered = self.discovered();
        let configuration = trust::find(&discovered.configurations, provider, &id)?;
        self.setup
            .plan(configuration, kind, &discovered.configurations)
    }

    /// The file is changed when this returns, whatever happens to the check that follows: a
    /// check that cannot start leaves the configuration unchecked for the user to check.
    ///
    /// Taking the hooks out also withdraws the approval, as the dialog says. It comes second, so
    /// a file that cannot be changed leaves the working connection alone.
    async fn apply_setup(
        &mut self,
        plan_id: u32,
        deadline: Instant,
    ) -> Result<TrustView, AppError> {
        if self.host.is_none() {
            return Err(self.unavailable);
        }
        let (configuration, kind) = self.setup.apply(plan_id)?;
        let id = configuration.wire_id();
        self.checks.forget(configuration.provider, &id);
        if kind == SetupKind::RemoveHooks {
            let reference = ConfigurationRef {
                provider: provider_view(configuration.provider),
                configuration_id: id,
            };
            return match self.revoke_trust(&reference, deadline).await {
                // Hooks the user never approved have nothing to withdraw.
                Err(AppError::NotFound) => {
                    let discovered = self.discovered();
                    self.trust_view(&discovered)
                }
                result => result,
            };
        }
        let discovered = self.discovered();
        if let Some(host) = self.host.as_deref() {
            let _ = self
                .checks
                .start(host, configuration, &discovered.configurations);
        }
        self.trust_view(&discovered)
    }

    fn stop(
        mut self,
        mut queue: mpsc::Receiver<Envelope>,
        backlog: VecDeque<Envelope>,
    ) -> ShutdownReport {
        queue.close();
        for envelope in backlog {
            envelope.reject(AppError::ShuttingDown);
        }
        while let Ok(envelope) = queue.try_recv() {
            envelope.reject(AppError::ShuttingDown);
        }
        let Some(mut host) = self.host.take() else {
            return ShutdownReport::Stopped;
        };
        match host.shutdown() {
            Ok(ShutdownOutcome::Stopped(_)) => ShutdownReport::Stopped,
            Ok(ShutdownOutcome::Draining(_)) => ShutdownReport::Draining,
            Err(_) => ShutdownReport::Failed,
        }
    }
}

type Waiter<T> = (Instant, Reply<T>);

/// Collects every dashboard request already waiting so one snapshot answers all of them.
/// Each keeps its own deadline.
fn coalesce_dashboard(
    first: Waiter<DashboardView>,
    backlog: &mut VecDeque<Envelope>,
    queue: &mut mpsc::Receiver<Envelope>,
) -> Vec<Waiter<DashboardView>> {
    let mut waiters = vec![first];
    let mut rest = VecDeque::with_capacity(backlog.len());
    let mut take = |envelope: Envelope, rest: &mut VecDeque<Envelope>| match envelope.request {
        Request::Dashboard(reply) => waiters.push((envelope.deadline, reply)),
        request => rest.push_back(Envelope {
            request,
            deadline: envelope.deadline,
        }),
    };
    for envelope in backlog.drain(..) {
        take(envelope, &mut rest);
    }
    // Bounded so the local backlog never grows past the queue's own capacity.
    while rest.len() < QUEUE_CAPACITY {
        match queue.try_recv() {
            Ok(envelope) => take(envelope, &mut rest),
            Err(_) => break,
        }
    }
    *backlog = rest;
    waiters
}

/// Shares one result among waiters without stretching any waiter's deadline: a waiter whose
/// deadline passes first gets `Timeout`. When every waiter has given up, the work is dropped;
/// as with any timeout, work already handed to the writer still finishes there.
async fn answer_by_deadline<T: Clone>(
    mut waiters: Vec<Waiter<T>>,
    work: impl Future<Output = Result<T, AppError>>,
) {
    let mut work = std::pin::pin!(work);
    let result = loop {
        let now = Instant::now();
        let (expired, live): (Vec<_>, Vec<_>) = waiters
            .into_iter()
            .partition(|(deadline, _)| *deadline <= now);
        for (_, reply) in expired {
            let _ = reply.send(Err(AppError::Timeout));
        }
        waiters = live;
        let Some(next) = waiters.iter().map(|(deadline, _)| *deadline).min() else {
            return;
        };
        tokio::select! {
            biased;
            result = &mut work => break result,
            () = tokio::time::sleep_until(next.into()) => {}
        }
    };
    let now = Instant::now();
    for (deadline, reply) in waiters {
        let _ = reply.send(if deadline <= now {
            Err(AppError::Timeout)
        } else {
            result.clone()
        });
    }
}

/// Runs a host request until it succeeds or the deadline passes. While the maintenance slot
/// is occupied the request is retried. A timed-out request is not cancelled in the writer;
/// its result is discarded.
async fn until_deadline<T, F, Fut>(deadline: Instant, mut request: F) -> Result<T, AppError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, RuntimeError>>,
{
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(AppError::Timeout);
        }
        match tokio::time::timeout(remaining, request()).await {
            Err(_) => return Err(AppError::Timeout),
            Ok(Err(RuntimeError::Pipeline(PipelineError::Capacity))) => {
                tokio::time::sleep(SLOT_RETRY.min(remaining)).await;
            }
            Ok(result) => return result.map_err(AppError::from),
        }
    }
}

/// Returns `None` when a stop signal arrives first. The unfinished future is dropped.
async fn interruptible<F: Future>(stop: &mut watch::Receiver<bool>, work: F) -> Option<F::Output> {
    tokio::select! {
        biased;
        _ = stop.changed() => None,
        output = work => Some(output),
    }
}

async fn sleep_until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => pending().await,
    }
}

async fn revision_changed(revisions: Option<&mut watch::Receiver<u64>>) -> bool {
    match revisions {
        Some(revisions) => revisions.changed().await.is_ok(),
        None => pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn waiter(after: Duration) -> (Waiter<u8>, oneshot::Receiver<Result<u8, AppError>>) {
        let (reply, response) = oneshot::channel();
        ((Instant::now() + after, reply), response)
    }

    #[test]
    fn a_shared_result_never_extends_a_waiters_deadline() {
        let (early, early_answer) = waiter(Duration::from_millis(20));
        let (late, late_answer) = waiter(Duration::from_secs(5));
        let started = Instant::now();
        block_on(answer_by_deadline(vec![late, early], async {
            tokio::time::sleep(Duration::from_millis(150)).await;
            Ok(7)
        }));
        assert!(started.elapsed() >= Duration::from_millis(150));
        assert_eq!(
            early_answer.blocking_recv().unwrap(),
            Err(AppError::Timeout)
        );
        assert_eq!(late_answer.blocking_recv().unwrap(), Ok(7));
    }

    #[test]
    fn the_early_waiter_is_answered_at_its_own_deadline() {
        let (early, mut early_answer) = waiter(Duration::from_millis(20));
        let (late, _late_answer) = waiter(Duration::from_secs(5));
        block_on(async {
            let shared = answer_by_deadline(vec![early, late], async {
                tokio::time::sleep(Duration::from_millis(400)).await;
                Ok(7)
            });
            let early_seen = async {
                loop {
                    if let Ok(answer) = early_answer.try_recv() {
                        return answer;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let started = Instant::now();
            tokio::select! {
                () = shared => panic!("the shared work finished first"),
                answer = early_seen => {
                    assert_eq!(answer, Err(AppError::Timeout));
                    assert!(started.elapsed() < Duration::from_millis(300));
                }
            }
        });
    }

    #[test]
    fn work_stops_when_every_waiter_has_timed_out() {
        let (only, answer) = waiter(Duration::from_millis(20));
        let started = Instant::now();
        block_on(answer_by_deadline(vec![only], async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(7)
        }));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(answer.blocking_recv().unwrap(), Err(AppError::Timeout));
    }
}
