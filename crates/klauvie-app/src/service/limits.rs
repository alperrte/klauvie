//! What asking Codex and asking Claude for plan limits have in common: one short reading at a
//! time, planned by a [`Schedule`], and the reason shown when there are no current limits.

use std::time::{Duration, Instant, SystemTime};

use klauvie_domain::{Provider, UsageReport};
use klauvie_integrations::{
    NoLimits, PanelTrustStatus, PanelTrustValidity, ProviderRead, ProviderReadError,
    ProviderReport, RuntimeHost, Scope,
};

use super::schedule::Schedule;
use crate::dto::UsageGap;

/// Startup work and the first dashboard come before the first reading.
pub(super) const FIRST_DELAY: Duration = Duration::from_secs(15);
/// Between two readings, however busy the provider is.
const INTERVAL: Duration = Duration::from_secs(5 * 60);
/// The provider gets this long after a reset before it is asked about the new period.
const RENEWAL_DELAY: Duration = Duration::from_secs(60);

/// Why there are no current limits of a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LimitsProblem {
    /// The user has not approved the connection of their own account.
    NotApproved,
    /// No extension of the provider with a program for this computer.
    NotInstalled,
    NoPlan,
    Failed,
}

/// The reading in progress, the plan for the next one and why the last one brought no limits.
pub(super) struct Reader<T> {
    pub(super) schedule: Schedule,
    pub(super) reading: Option<ProviderRead<T>>,
    pub(super) problem: Option<LimitsProblem>,
}

impl<T> Default for Reader<T> {
    fn default() -> Self {
        Self {
            schedule: Schedule::new(INTERVAL),
            reading: None,
            problem: None,
        }
    }
}

impl<T: Send + 'static> Reader<T> {
    /// Without an approval nothing is planned, and a reading in progress stops.
    pub(super) fn not_approved() -> Self {
        Self {
            problem: Some(LimitsProblem::NotApproved),
            ..Self::default()
        }
    }

    /// What the UI says about missing or old limits. `known`: some limits are stored.
    pub(super) fn gap(&self, known: bool) -> Option<UsageGap> {
        match self.problem {
            Some(LimitsProblem::NotApproved) => Some(UsageGap::NotApproved),
            Some(LimitsProblem::NotInstalled) => Some(UsageGap::NotInstalled),
            Some(LimitsProblem::NoPlan) => Some(UsageGap::NoPlan),
            Some(LimitsProblem::Failed) => Some(UsageGap::Failed),
            None => (!known).then_some(UsageGap::Waiting),
        }
    }

    /// None while nothing is planned or a reading is in progress.
    pub(super) fn wake(&self) -> Option<tokio::time::Instant> {
        if self.reading.is_some() {
            return None;
        }
        self.schedule.due().map(tokio::time::Instant::from_std)
    }

    /// Waits forever while there is no reading.
    pub(super) async fn finished(&mut self) -> Result<T, ProviderReadError> {
        match self.reading.as_mut() {
            Some(reading) => reading.finished().await,
            None => std::future::pending().await,
        }
    }

    /// Provider activity asks for a reading, unless one is running or none is allowed.
    pub(super) fn observe(&mut self, newest: Option<SystemTime>) {
        if self.reading.is_none() && self.problem != Some(LimitsProblem::NotApproved) {
            self.schedule.observe(newest, Instant::now());
        }
    }

    /// Looked for again with the next activity: an update replaces the program's folder.
    pub(super) fn not_installed(&mut self) {
        self.problem = Some(LimitsProblem::NotInstalled);
        self.schedule.succeeded(Instant::now());
    }

    pub(super) fn failed(&mut self) {
        self.problem = Some(LimitsProblem::Failed);
        self.schedule.failed(Instant::now());
    }

    /// Hands a finished reading's limits to storage and plans the next one.
    pub(super) fn take_limits(&mut self, host: &RuntimeHost, usage: Result<UsageReport, NoLimits>) {
        match usage {
            Ok(usage) => {
                let renewal = renewal(&usage, SystemTime::now());
                let stored = host.submit_report(ProviderReport {
                    titles: Vec::new(),
                    usage: Some(usage),
                });
                if stored.is_err() {
                    return self.failed();
                }
                self.problem = None;
                let now = Instant::now();
                self.schedule.succeeded(now);
                if let Some(at) = renewal_at(renewal, now) {
                    self.schedule.propose(at);
                }
            }
            Err(NoLimits::NoPlan) => {
                self.problem = Some(LimitsProblem::NoPlan);
                self.schedule.succeeded(Instant::now());
            }
            Err(NoLimits::Unavailable) => self.failed(),
        }
    }
}

/// When the limits are read again although nobody uses the provider: `left` until a limit the
/// user was warned about starts again.
fn renewal_at(left: Option<Duration>, now: Instant) -> Option<Instant> {
    now.checked_add(left? + RENEWAL_DELAY)
}

/// The nearest reset among the limits that have reached a level worth a notice.
fn renewal(usage: &UsageReport, now: SystemTime) -> Option<Duration> {
    usage
        .windows()
        .iter()
        .filter(|window| window.used.level().is_some())
        .filter_map(|window| window.resets_at?.duration_since(now).ok())
        .min()
}

/// The user's own approved connection. A project's approval says nothing about the account, so
/// it does not count.
pub(super) fn approved(
    approvals: &[PanelTrustStatus],
    provider: Provider,
) -> Option<&PanelTrustStatus> {
    approvals
        .iter()
        .filter(|status| {
            status.provider == provider
                && status.scope == Some(Scope::User)
                && status.validity == PanelTrustValidity::Valid
        })
        .max_by_key(|status| status.approved_at)
}

#[cfg(test)]
mod tests {
    use klauvie_domain::UsedShare;
    use klauvie_domain::{ConfigurationId, UsageAccount, UsagePeriod, UsageSource, UsageWindow};

    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    #[test]
    fn a_limit_worth_a_notice_is_read_again_after_its_reset() {
        let read_at = SystemTime::now();
        let report = |percent| {
            let window = |period: UsagePeriod, used, left| {
                UsageWindow::new(
                    period,
                    UsedShare::from_percent(used).unwrap(),
                    Some(read_at + left),
                    read_at,
                )
                .unwrap()
            };
            UsageReport::new(
                Provider::Codex,
                UsageAccount::new(&"a".repeat(64)).unwrap(),
                UsageSource::Account,
                read_at,
                vec![
                    window(UsagePeriod::FIVE_HOURS, 10.0, HOUR),
                    window(UsagePeriod::WEEK, percent, 48 * HOUR),
                ],
            )
            .unwrap()
        };
        assert_eq!(renewal(&report(40.0), read_at), None);
        assert_eq!(renewal(&report(91.0), read_at), Some(48 * HOUR));

        let now = Instant::now();
        let mut schedule = Schedule::new(INTERVAL);
        schedule.succeeded(now);
        assert_eq!(renewal_at(None, now), None);
        schedule.propose(renewal_at(Some(HOUR), now).unwrap());
        assert_eq!(schedule.due(), Some(now + HOUR + RENEWAL_DELAY));
        // Activity before that still gets its own, earlier reading.
        schedule.observe(Some(SystemTime::now()), now);
        assert_eq!(schedule.due(), Some(now + INTERVAL));
    }

    #[test]
    fn only_a_valid_approval_of_the_users_own_account_counts() {
        let status = |provider, scope, validity| PanelTrustStatus {
            provider,
            configuration: ConfigurationId::new("c").unwrap(),
            scope,
            surface: None,
            directory: r"\\?\C:\Users\someone\.codex".into(),
            approved_at: SystemTime::UNIX_EPOCH,
            contract_version: 3,
            validity,
            selected: Vec::new(),
            active: Vec::new(),
            withdrawn_by_contract: Vec::new(),
        };
        use PanelTrustValidity::{NeedsReapproval, Valid};
        let refused = [
            status(Provider::Claude, Some(Scope::User), Valid),
            status(Provider::Codex, Some(Scope::Project), Valid),
            status(Provider::Codex, None, Valid),
            status(Provider::Codex, Some(Scope::User), NeedsReapproval),
        ];
        assert_eq!(approved(&refused, Provider::Codex), None);
        let known = [
            refused[0].clone(),
            status(Provider::Codex, Some(Scope::User), Valid),
        ];
        assert_eq!(approved(&known, Provider::Codex), Some(&known[1]));
        assert_eq!(approved(&known, Provider::Claude), Some(&known[0]));
    }
}
