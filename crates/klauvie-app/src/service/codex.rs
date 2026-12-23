//! When Klauvie asks Codex for its plan limits and conversation titles. A reading starts a
//! short process, so it follows Codex activity instead of a clock: while nobody uses Codex
//! nothing runs, and while somebody does there are at least five minutes between two readings.

use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use klauvie_domain::{Provider, SessionKey, UsageReport};
use klauvie_integrations::{
    CodexRead, CodexReadError, CodexReading, MAX_CODEX_TITLES, NoCodexLimits, PanelTrustStatus,
    PanelTrustValidity, ProviderReport, Scope, find_codex_program,
};

use super::Actor;
use crate::{dto::UsageGap, trust};

/// Startup work and the first dashboard come before the first reading.
const FIRST_DELAY: Duration = Duration::from_secs(15);
/// Activity comes in bursts; the reading follows once the burst had time to count.
const SETTLE: Duration = Duration::from_secs(20);
const MIN_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Pause after the first, second, … failure in a row.
const BACKOFF: [Duration; 4] = [
    Duration::from_secs(5 * 60),
    Duration::from_secs(10 * 60),
    Duration::from_secs(20 * 60),
    Duration::from_secs(60 * 60),
];
/// Failures in a row that are tried again without a new reason.
const RETRIES: usize = 3;
/// The provider gets this long after a reset before it is asked about the new period.
const RENEWAL_DELAY: Duration = Duration::from_secs(60);

/// Why there are no current Codex limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CodexProblem {
    /// The user has not approved the Codex connection of their own account.
    NotApproved,
    /// No Codex extension with a program for this computer.
    NotInstalled,
    NoPlan,
    Failed,
}

#[derive(Default)]
struct Schedule {
    due: Option<Instant>,
    earliest: Option<Instant>,
    failures: usize,
    /// The newest Codex activity the last reading knows about.
    covered: Option<SystemTime>,
}

impl Schedule {
    /// Reads at `at`, or as soon as the interval allows. An earlier plan stays.
    fn propose(&mut self, at: Instant) {
        let at = self.earliest.map_or(at, |earliest| at.max(earliest));
        self.due = Some(self.due.map_or(at, |due| due.min(at)));
    }

    fn observe(&mut self, newest: Option<SystemTime>, now: Instant) {
        if newest > self.covered {
            self.propose(now + SETTLE);
        }
    }

    fn started(&mut self, newest: Option<SystemTime>) {
        self.due = None;
        self.covered = newest;
    }

    /// `renewal`: when a limit the user was warned about starts again.
    fn succeeded(&mut self, renewal: Option<Duration>, now: Instant) {
        self.failures = 0;
        self.earliest = Some(now + MIN_INTERVAL);
        if let Some(at) = renewal.and_then(|left| now.checked_add(left + RENEWAL_DELAY)) {
            self.propose(at);
        }
    }

    fn failed(&mut self, now: Instant) {
        let pause = BACKOFF[self.failures.min(BACKOFF.len() - 1)];
        self.failures += 1;
        self.earliest = Some(now + pause);
        if self.failures <= RETRIES {
            self.propose(now);
        }
    }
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

/// The Codex folder of the user's own approved connection. A project's approval says nothing
/// about the account, so it does not count.
fn approved_home(approvals: &[PanelTrustStatus]) -> Option<PathBuf> {
    approvals
        .iter()
        .filter(|status| {
            status.provider == Provider::Codex
                && status.scope == Some(Scope::User)
                && status.validity == PanelTrustValidity::Valid
        })
        .max_by_key(|status| status.approved_at)
        .map(|status| PathBuf::from(trust::shown_directory(&status.directory)))
}

/// The reading in progress, the plan for the next one and why the last one brought no limits.
#[derive(Default)]
pub(super) struct Codex {
    schedule: Schedule,
    reading: Option<CodexRead>,
    problem: Option<CodexProblem>,
}

impl Codex {
    pub(super) fn problem(&self) -> Option<CodexProblem> {
        self.problem
    }

    /// What the UI says about missing or old limits. `known`: some limits are stored.
    pub(super) fn gap(&self, known: bool) -> Option<UsageGap> {
        match self.problem {
            Some(CodexProblem::NotApproved) => Some(UsageGap::NotApproved),
            Some(CodexProblem::NotInstalled) => Some(UsageGap::NotInstalled),
            Some(CodexProblem::NoPlan) => Some(UsageGap::NoPlan),
            Some(CodexProblem::Failed) => Some(UsageGap::Failed),
            None => (!known).then_some(UsageGap::Waiting),
        }
    }

    /// None while nothing is planned or a reading is in progress.
    pub(super) fn wake(&self) -> Option<tokio::time::Instant> {
        if self.reading.is_some() {
            return None;
        }
        self.schedule.due.map(tokio::time::Instant::from_std)
    }

    /// Waits forever while there is no reading.
    pub(super) async fn finished(&mut self) -> Result<CodexReading, CodexReadError> {
        match self.reading.as_mut() {
            Some(reading) => reading.finished().await,
            None => std::future::pending().await,
        }
    }
}

impl Actor {
    pub(super) fn codex_home(&self) -> Option<PathBuf> {
        approved_home(self.host.as_deref()?.panel_trust_status())
    }

    fn newest_codex_activity(&self) -> Option<SystemTime> {
        let sessions = self.host.as_deref()?.recent_sessions(Provider::Codex, 1);
        sessions.first().map(|(_, seen)| *seen)
    }

    /// After a launch and after every change of an approval.
    pub(super) fn codex_approval_changed(&mut self, delay: bool) {
        if !self.config.read_codex {
            return;
        }
        if self.codex_home().is_none() {
            // Dropping a reading in progress stops it.
            self.codex = Codex {
                problem: Some(CodexProblem::NotApproved),
                ..Codex::default()
            };
        } else if self.codex.problem == Some(CodexProblem::NotApproved) || delay {
            self.codex.problem = None;
            let delay = if delay { FIRST_DELAY } else { Duration::ZERO };
            self.codex.schedule.propose(Instant::now() + delay);
        }
    }

    /// Called when stored data changed, which every Codex event does.
    pub(super) fn codex_observe(&mut self) {
        if self.config.read_codex
            && self.codex.reading.is_none()
            && self.codex.problem != Some(CodexProblem::NotApproved)
        {
            let newest = self.newest_codex_activity();
            self.codex.schedule.observe(newest, Instant::now());
        }
    }

    pub(super) fn codex_start(&mut self) {
        let newest = self.newest_codex_activity();
        self.codex.schedule.started(newest);
        let Some(home) = self.codex_home() else {
            self.codex.problem = Some(CodexProblem::NotApproved);
            return;
        };
        let Some(program) = trust::user_home().and_then(|home| find_codex_program(&home)) else {
            self.codex.problem = Some(CodexProblem::NotInstalled);
            self.codex.schedule.succeeded(None, Instant::now());
            return;
        };
        // Sessions that are only stored count when the user has them in view.
        let mut sessions: Vec<SessionKey> = self
            .host
            .as_deref()
            .map(|host| host.recent_sessions(Provider::Codex, MAX_CODEX_TITLES))
            .unwrap_or_default()
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        for key in self.workspaces.keys() {
            if key.provider == Provider::Codex && !sessions.contains(key) {
                sessions.push(key.clone());
            }
        }
        sessions.truncate(MAX_CODEX_TITLES);
        match CodexRead::start(&program, &home, sessions) {
            Ok(reading) => self.codex.reading = Some(reading),
            Err(_) => self.codex_failed(),
        }
    }

    pub(super) fn codex_done(&mut self, outcome: Result<CodexReading, CodexReadError>) {
        self.codex.reading = None;
        let Ok(reading) = outcome else {
            return self.codex_failed();
        };
        let Some(host) = self.host.as_deref() else {
            return;
        };
        for title in reading.titles {
            // A title that finds no room is asked for again with the next reading.
            let _ = host.submit_report(ProviderReport {
                title: Some(title),
                usage: None,
            });
        }
        match reading.usage {
            Ok(usage) => {
                let renewal = renewal(&usage, SystemTime::now());
                let stored = host.submit_report(ProviderReport {
                    title: None,
                    usage: Some(usage),
                });
                if stored.is_err() {
                    return self.codex_failed();
                }
                self.codex.problem = None;
                self.codex.schedule.succeeded(renewal, Instant::now());
            }
            Err(NoCodexLimits::NoPlan) => {
                self.codex.problem = Some(CodexProblem::NoPlan);
                self.codex.schedule.succeeded(None, Instant::now());
            }
            Err(NoCodexLimits::Unavailable) => return self.codex_failed(),
        }
        // What happened while Codex was answering is not in this reading.
        self.codex_observe();
    }

    fn codex_failed(&mut self) {
        self.codex.problem = Some(CodexProblem::Failed);
        self.codex.schedule.failed(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use klauvie_domain::UsedShare;
    use klauvie_domain::{ConfigurationId, UsageAccount, UsagePeriod, UsageSource, UsageWindow};

    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    #[test]
    fn nothing_is_read_without_new_activity() {
        let now = Instant::now();
        let seen = SystemTime::now();
        let mut schedule = Schedule::default();
        schedule.observe(None, now);
        assert_eq!(schedule.due, None);
        schedule.observe(Some(seen), now);
        assert_eq!(schedule.due, Some(now + SETTLE));
        schedule.started(Some(seen));
        schedule.succeeded(None, now);
        // The same activity again, an hour later: idle Codex costs no process.
        schedule.observe(Some(seen), now + HOUR);
        assert_eq!(schedule.due, None);
    }

    #[test]
    fn constant_activity_keeps_the_interval() {
        let now = Instant::now();
        let mut seen = SystemTime::now();
        let mut schedule = Schedule::default();
        schedule.started(Some(seen));
        schedule.succeeded(None, now);
        for second in 1..100 {
            seen += Duration::from_secs(1);
            schedule.observe(Some(seen), now + Duration::from_secs(second));
        }
        assert_eq!(schedule.due, Some(now + MIN_INTERVAL));
    }

    #[test]
    fn failures_wait_longer_and_stop_by_themselves() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        for pause in &BACKOFF[..RETRIES] {
            schedule.started(None);
            schedule.failed(now);
            assert_eq!(schedule.due, Some(now + *pause));
        }
        schedule.started(None);
        schedule.failed(now);
        assert_eq!(schedule.due, None);
        // New activity is a new reason, but not before the pause ends.
        schedule.observe(Some(SystemTime::now()), now);
        assert_eq!(schedule.due, Some(now + HOUR));
    }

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
        let mut schedule = Schedule::default();
        schedule.succeeded(Some(HOUR), now);
        assert_eq!(schedule.due, Some(now + HOUR + RENEWAL_DELAY));
        // Activity before that still gets its own, earlier reading.
        schedule.observe(Some(SystemTime::now()), now);
        assert_eq!(schedule.due, Some(now + MIN_INTERVAL));
    }

    #[test]
    fn only_a_valid_approval_of_the_users_own_codex_counts() {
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
        assert_eq!(approved_home(&refused), None);
        assert_eq!(
            approved_home(&[status(Provider::Codex, Some(Scope::User), Valid)]),
            Some(PathBuf::from(r"C:\Users\someone\.codex"))
        );
    }
}
