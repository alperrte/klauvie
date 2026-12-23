use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use crate::{Action, Configuration, HookError, HookPlan, PanelDelivery, storage::read_optional};

static ACTIVE_CHECKS: AtomicUsize = AtomicUsize::new(0);
const MAX_CHECKS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionHealth {
    Checking,
    Configured,
    Verified,
    NeedsRepair,
    Unknown,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverHealth {
    Authenticated,
    Offline,
    Unknown,
}

/// Only `HealthCheck` creates a report, bound to the configuration it checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealthReport {
    pub status: ConnectionHealth,
    pub receiver: ReceiverHealth,
    pub provider_review_may_be_required: bool,
    /// The hooks work but carry the shorter time limit Klauvie wrote first. An approved repair
    /// renews it; the connection stays healthy without one.
    pub time_limit_outdated: bool,
    /// The checked configuration's identity; None before a result.
    pub(crate) configuration: Option<blake3::Hash>,
}

impl HealthReport {
    /// True when this report verified the connection of `config` itself.
    pub fn verifies(&self, config: &Configuration) -> bool {
        self.status == ConnectionHealth::Verified
            && self.configuration.is_some()
            && self.configuration == identity(config)
    }
}

/// `Configuration::wire_id` as a fixed-size value, so the report stays `Copy`.
pub(crate) fn identity(config: &Configuration) -> Option<blake3::Hash> {
    blake3::Hash::from_hex(config.wire_id()).ok()
}

/// Attestation from a confirmed panel delivery, such as `RuntimeHost::panel_delivery`.
/// Bound to the configuration bytes observed when the evidence is created; create it right
/// after the delivery. It verifies the connection only and grants no trust.
pub struct ConnectionEvidence {
    path: PathBuf,
    fingerprint: blake3::Hash,
}

impl ConnectionEvidence {
    pub fn from_confirmed_panel_delivery(
        config: &Configuration,
        delivery: PanelDelivery,
    ) -> Result<Self, HookError> {
        if config.provider != delivery.provider
            || config.wire_id() != delivery.configuration.as_str()
        {
            return Err(HookError::InvalidSettings);
        }
        let path = config.hooks_path();
        let content = read_optional(&path)?.ok_or(HookError::InvalidSettings)?;
        Ok(Self {
            path,
            fingerprint: blake3::hash(&content),
        })
    }
}

pub struct HealthCheck {
    result: mpsc::Receiver<HealthReport>,
    deadline: Instant,
    cancelled: Arc<AtomicBool>,
    report: HealthReport,
}

impl HealthCheck {
    /// The probe checks an authenticated endpoint and should observe its own I/O deadline.
    pub fn start(
        config: Configuration,
        forwarder: PathBuf,
        overlapping: Vec<Configuration>,
        evidence: Option<ConnectionEvidence>,
        budget: Duration,
        probe: impl FnOnce() -> ReceiverHealth + Send + 'static,
    ) -> io::Result<Self> {
        let deadline = Instant::now()
            .checked_add(budget)
            .ok_or(io::ErrorKind::InvalidInput)?;
        ACTIVE_CHECKS
            .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_CHECKS).then_some(n + 1)
            })
            .map_err(|_| io::ErrorKind::WouldBlock)?;
        let permit = Permit;
        let (tx, result) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        thread::Builder::new().spawn(move || {
            let _permit = permit;
            let mut checked = inspect(&config, &forwarder, &overlapping, evidence);
            checked.configuration = identity(&config);
            if stop.load(Ordering::Acquire) || Instant::now() >= deadline {
                return;
            }
            if checked.status == ConnectionHealth::Configured {
                checked.receiver = probe();
                if checked.receiver == ReceiverHealth::Authenticated
                    && !checked.provider_review_may_be_required
                {
                    checked.status = ConnectionHealth::Verified;
                }
            }
            if !stop.load(Ordering::Acquire) && Instant::now() < deadline {
                let _ = tx.send(checked);
            }
        })?;
        Ok(Self {
            result,
            deadline,
            cancelled,
            report: report(ConnectionHealth::Checking),
        })
    }

    pub fn poll(&mut self) -> HealthReport {
        if self.report.status == ConnectionHealth::Checking {
            self.report = match self.result.try_recv() {
                Ok(report) => report,
                Err(mpsc::TryRecvError::Empty) if Instant::now() < self.deadline => self.report,
                Err(_) => {
                    self.cancelled.store(true, Ordering::Release);
                    report(ConnectionHealth::Unknown)
                }
            };
        }
        self.report
    }

    pub fn cancel(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.report = report(ConnectionHealth::Unknown);
    }
}

impl Drop for HealthCheck {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        ACTIVE_CHECKS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn report(status: ConnectionHealth) -> HealthReport {
    HealthReport {
        status,
        receiver: ReceiverHealth::Unknown,
        provider_review_may_be_required: true,
        time_limit_outdated: false,
        configuration: None,
    }
}

fn inspect(
    config: &Configuration,
    forwarder: &Path,
    overlapping: &[Configuration],
    evidence: Option<ConnectionEvidence>,
) -> HealthReport {
    let path = config.hooks_path();
    let before = match read_optional(&path) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return report(ConnectionHealth::Disconnected),
        Err(HookError::Io(_)) => return report(ConnectionHealth::Unknown),
        Err(_) => return report(ConnectionHealth::NeedsRepair),
    };
    match HookPlan::prepare(config, Action::Repair, forwarder, overlapping) {
        Ok(plan) if !plan.changes_file() || plan.renews_only_time_limit() => {
            let verified = evidence.is_some_and(|proof| {
                proof.path == path && proof.fingerprint == blake3::hash(&before)
            }) && matches!(read_optional(&path), Ok(Some(after)) if after == before);
            HealthReport {
                provider_review_may_be_required: !verified,
                time_limit_outdated: plan.renews_only_time_limit(),
                ..report(ConnectionHealth::Configured)
            }
        }
        Ok(_)
        | Err(
            HookError::InvalidSettings
            | HookError::InvalidForwarder
            | HookError::ConflictingHook
            | HookError::UnsafePath
            | HookError::UnsafePermissions,
        ) => report(ConnectionHealth::NeedsRepair),
        Err(_) => report(ConnectionHealth::Unknown),
    }
}
