//! Plan limits as a provider reported them. A value exists only when the provider sent it: a
//! missing window stays missing and nothing here invents, extrapolates or resets a percentage.

use std::time::{Duration, SystemTime};

use crate::Provider;

/// Windows kept per account. Claude reports two, Codex at most two.
pub const MAX_USAGE_WINDOWS: usize = 4;
/// Two reset times this close name the same period: providers derive the time from a countdown,
/// so it moves by seconds between readings.
pub const RESET_TOLERANCE: Duration = Duration::from_secs(10 * 60);
const MAX_PERIOD_MINUTES: u32 = 366 * 24 * 60;

/// An opaque key that keeps accounts apart: 64 lower-case hexadecimal digits. It is a digest or
/// a configuration ID, never a name, an email address or a provider's own account ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UsageAccount(Box<str>);

impl UsageAccount {
    pub fn new(value: &str) -> Option<Self> {
        let valid = value.len() == 64
            && value
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        valid.then(|| Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How long a limit window lasts, in minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UsagePeriod(u32);

impl UsagePeriod {
    pub const FIVE_HOURS: Self = Self(5 * 60);
    pub const WEEK: Self = Self(7 * 24 * 60);

    pub fn from_minutes(minutes: u32) -> Option<Self> {
        (1..=MAX_PERIOD_MINUTES)
            .contains(&minutes)
            .then_some(Self(minutes))
    }

    pub const fn minutes(self) -> u32 {
        self.0
    }

    pub const fn duration(self) -> Duration {
        Duration::from_secs(self.0 as u64 * 60)
    }
}

/// The used share of a limit in hundredths of a percent, 0..=10 000.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UsedShare(u16);

impl UsedShare {
    pub const FULL: Self = Self(10_000);

    /// A finite percentage from 0. Extra usage can pass 100, which still means "nothing left".
    pub fn from_percent(percent: f64) -> Option<Self> {
        if !percent.is_finite() || !(0.0..=1_000.0).contains(&percent) {
            return None;
        }
        let share = (percent * 100.0).round().min(f64::from(Self::FULL.0));
        // Rounding must not announce exhaustion the provider did not report.
        if percent < 100.0 && share >= f64::from(Self::FULL.0) {
            return Some(Self(Self::FULL.0 - 1));
        }
        Some(Self(share as u16))
    }

    pub fn from_hundredths(value: u16) -> Option<Self> {
        (value <= Self::FULL.0).then_some(Self(value))
    }

    pub const fn hundredths(self) -> u16 {
        self.0
    }

    /// The highest warning level this share has reached.
    pub fn level(self) -> Option<UsageLevel> {
        match self.0 {
            10_000.. => Some(UsageLevel::Exhausted),
            9_000.. => Some(UsageLevel::Ninety),
            7_500.. => Some(UsageLevel::SeventyFive),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UsageLevel {
    SeventyFive,
    Ninety,
    Exhausted,
}

/// One limit window at the moment it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageWindow {
    pub period: UsagePeriod,
    pub used: UsedShare,
    /// When the provider says the window starts again. None when it did not say.
    pub resets_at: Option<SystemTime>,
}

impl UsageWindow {
    /// None when the reset time cannot belong to a current window of this length: it has
    /// passed already, or lies further ahead than the window is long.
    pub fn new(
        period: UsagePeriod,
        used: UsedShare,
        resets_at: Option<SystemTime>,
        read_at: SystemTime,
    ) -> Option<Self> {
        if let Some(resets_at) = resets_at {
            let latest = read_at
                .checked_add(period.duration())?
                .checked_add(RESET_TOLERANCE)?;
            if resets_at <= read_at || resets_at > latest {
                return None;
            }
        }
        Some(Self {
            period,
            used,
            resets_at,
        })
    }

    /// The window has started again since this reading, so the reading is no longer current.
    /// What the new window holds is unknown until the provider says so.
    pub fn is_over(&self, now: SystemTime) -> bool {
        self.resets_at.is_some_and(|at| at <= now)
    }
}

/// Where a reading comes from, which decides what an older-looking value means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageSource {
    /// One session's copy of the values from its last reply. Another session may know more.
    Session,
    /// The account itself was asked. The reading is complete and replaces earlier ones.
    Account,
}

/// The limits of one account in one reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageReport {
    pub provider: Provider,
    pub account: UsageAccount,
    pub source: UsageSource,
    pub read_at: SystemTime,
    windows: Vec<UsageWindow>,
}

impl UsageReport {
    /// None when there is no window, too many, or two of the same length.
    pub fn new(
        provider: Provider,
        account: UsageAccount,
        source: UsageSource,
        read_at: SystemTime,
        mut windows: Vec<UsageWindow>,
    ) -> Option<Self> {
        windows.sort_unstable_by_key(|window| window.period);
        let distinct = windows
            .windows(2)
            .all(|pair| pair[0].period != pair[1].period);
        (distinct && (1..=MAX_USAGE_WINDOWS).contains(&windows.len())).then_some(Self {
            provider,
            account,
            source,
            read_at,
            windows,
        })
    }

    /// Shortest window first.
    pub fn windows(&self) -> &[UsageWindow] {
        &self.windows
    }
}

/// What a new reading of a window means next to the stored one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageChange {
    /// The stored value is at least as recent. Nothing changes.
    Stale,
    /// The same period, or the first reading of this window.
    SamePeriod,
    /// The stored period had ended and the provider reported the next one.
    Renewed,
    /// Another period although the stored one has not ended: another plan or sign-in.
    Replaced,
}

impl UsageChange {
    pub fn between(
        stored: Option<&UsageWindow>,
        next: &UsageWindow,
        source: UsageSource,
        read_at: SystemTime,
    ) -> Self {
        let Some(stored) = stored else {
            return Self::SamePeriod;
        };
        if same_reset(stored.resets_at, next.resets_at) {
            // Usage only grows within a period, so a smaller copy is an older copy.
            return if source == UsageSource::Session && next.used < stored.used {
                Self::Stale
            } else {
                Self::SamePeriod
            };
        }
        match (stored.resets_at, next.resets_at) {
            (Some(before), Some(after)) if before <= read_at && after > before => Self::Renewed,
            // A session copy without a reset time cannot be placed in a period.
            (Some(_), None) if source == UsageSource::Session => Self::Stale,
            // An account names no reset time while no window is running. Usage never falls
            // within a period, so a lower value after the reset belongs to the next one. A
            // value worth a warning that did not fall is still the ended period's.
            (Some(before), None) if before <= read_at => {
                if next.used < stored.used {
                    Self::Renewed
                } else if next.used.level().is_some() {
                    Self::Stale
                } else {
                    Self::Replaced
                }
            }
            _ => Self::Replaced,
        }
    }
}

/// Whether two reset times name the same period.
pub fn same_reset(a: Option<SystemTime>, b: Option<SystemTime>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let gap = a.duration_since(b).unwrap_or_else(|error| error.duration());
            gap <= RESET_TOLERANCE
        }
        _ => false,
    }
}

/// Something about a limit worth telling the user once per account and period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageNotice {
    Reached(UsageLevel),
    /// The provider confirmed a new period after the user was warned about the previous one.
    Renewed,
}

impl UsageNotice {
    /// `announced` is the highest level already announced for the period of `next`;
    /// `warned_before` says whether the previous period had an announced level.
    pub fn decide(
        change: UsageChange,
        next: &UsageWindow,
        announced: Option<UsageLevel>,
        warned_before: bool,
    ) -> Option<Self> {
        if change == UsageChange::Stale {
            return None;
        }
        match next.used.level() {
            Some(level) if announced.is_none_or(|known| level > known) => {
                Some(Self::Reached(level))
            }
            None if change == UsageChange::Renewed && warned_before => Some(Self::Renewed),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
    }

    fn window(percent: f64, resets: Option<u64>) -> UsageWindow {
        UsageWindow {
            period: UsagePeriod::FIVE_HOURS,
            used: UsedShare::from_percent(percent).unwrap(),
            resets_at: resets.map(at),
        }
    }

    #[test]
    fn shares_are_bounded_and_never_round_up_to_exhausted() {
        for invalid in [-0.1, f64::NAN, f64::INFINITY, 1_000.1] {
            assert!(UsedShare::from_percent(invalid).is_none(), "{invalid}");
        }
        assert_eq!(UsedShare::from_percent(23.456).unwrap().hundredths(), 2_346);
        assert_eq!(UsedShare::from_percent(112.0), Some(UsedShare::FULL));
        assert_eq!(
            UsedShare::from_percent(99.999).unwrap().level(),
            Some(UsageLevel::Ninety)
        );
        assert!(UsedShare::from_hundredths(10_001).is_none());
    }

    #[test]
    fn levels_start_exactly_at_their_threshold() {
        let level = |percent| UsedShare::from_percent(percent).unwrap().level();
        assert_eq!(level(74.99), None);
        assert_eq!(level(75.0), Some(UsageLevel::SeventyFive));
        assert_eq!(level(90.0), Some(UsageLevel::Ninety));
        assert_eq!(level(100.0), Some(UsageLevel::Exhausted));
    }

    #[test]
    fn a_reset_time_must_fit_a_current_window() {
        let build = |resets| {
            UsageWindow::new(
                UsagePeriod::FIVE_HOURS,
                UsedShare::FULL,
                Some(at(resets)),
                at(1_000),
            )
        };
        assert!(build(1_000).is_none(), "already over");
        assert!(build(1_001).is_some());
        assert!(build(1_000 + 5 * 3600 + 600).is_some());
        assert!(
            build(1_000 + 5 * 3600 + 601).is_none(),
            "longer than the window"
        );
    }

    #[test]
    fn accounts_are_opaque_digests() {
        assert!(UsageAccount::new(&"a1".repeat(32)).is_some());
        assert!(UsageAccount::new("someone@example.com").is_none());
        assert!(UsageAccount::new(&"A1".repeat(32)).is_none());
    }

    #[test]
    fn reports_need_one_to_four_distinct_windows() {
        let report = |windows| {
            UsageReport::new(
                Provider::Claude,
                UsageAccount::new(&"a1".repeat(32)).unwrap(),
                UsageSource::Session,
                at(0),
                windows,
            )
        };
        assert!(report(vec![]).is_none());
        assert!(report(vec![window(1.0, None), window(2.0, None)]).is_none());
        let week = UsageWindow {
            period: UsagePeriod::WEEK,
            ..window(5.0, None)
        };
        let sorted = report(vec![week, window(1.0, None)]).unwrap();
        assert_eq!(sorted.windows()[0].period, UsagePeriod::FIVE_HOURS);
    }

    #[test]
    fn an_idle_sessions_older_copy_never_lowers_a_newer_value() {
        let stored = window(60.0, Some(9_000));
        let older = window(20.0, Some(9_030));
        let change = |source| UsageChange::between(Some(&stored), &older, source, at(0));
        assert_eq!(change(UsageSource::Session), UsageChange::Stale);
        // Asking the account is authoritative: a credit can lower the value.
        assert_eq!(change(UsageSource::Account), UsageChange::SamePeriod);
    }

    #[test]
    fn renewal_needs_an_ended_period_and_a_later_one() {
        let stored = window(95.0, Some(1_000));
        let next = window(1.0, Some(19_000));
        let change =
            |read| UsageChange::between(Some(&stored), &next, UsageSource::Session, at(read));
        assert_eq!(change(1_000), UsageChange::Renewed);
        assert_eq!(change(500), UsageChange::Replaced, "another sign-in");
    }

    #[test]
    fn an_account_without_a_running_window_confirms_a_renewal_by_a_lower_value() {
        let stored = window(95.0, Some(1_000));
        let change = |stored: &UsageWindow, percent, source, read| {
            UsageChange::between(Some(stored), &window(percent, None), source, at(read))
        };
        use UsageSource::{Account, Session};
        assert_eq!(change(&stored, 0.0, Account, 1_000), UsageChange::Renewed);
        assert_eq!(change(&stored, 95.0, Account, 1_000), UsageChange::Stale);
        assert_eq!(change(&stored, 0.0, Session, 1_000), UsageChange::Stale);
        assert_eq!(
            change(&stored, 0.0, Account, 999),
            UsageChange::Replaced,
            "time that has not come yet proves nothing"
        );
        let idle = window(0.0, Some(1_000));
        assert_eq!(change(&idle, 0.0, Account, 1_000), UsageChange::Replaced);
    }

    #[test]
    fn notices_come_once_per_level_and_renewal_only_after_a_warning() {
        use UsageChange::{Renewed, SamePeriod, Stale};
        let decide = UsageNotice::decide;
        let ninety = window(92.0, Some(1));
        assert_eq!(
            decide(SamePeriod, &ninety, None, false),
            Some(UsageNotice::Reached(UsageLevel::Ninety)),
            "only the highest level is announced"
        );
        assert_eq!(
            decide(SamePeriod, &ninety, Some(UsageLevel::Ninety), false),
            None
        );
        assert_eq!(
            decide(
                SamePeriod,
                &window(80.0, Some(1)),
                Some(UsageLevel::Ninety),
                false
            ),
            None
        );
        assert_eq!(decide(Stale, &ninety, None, true), None);
        let fresh = window(2.0, Some(1));
        assert_eq!(
            decide(Renewed, &fresh, None, true),
            Some(UsageNotice::Renewed)
        );
        assert_eq!(decide(Renewed, &fresh, None, false), None);
        assert_eq!(decide(SamePeriod, &fresh, None, true), None);
    }
}
