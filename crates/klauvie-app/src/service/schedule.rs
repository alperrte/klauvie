//! When something outside Klauvie is read again. A reading follows the provider's activity
//! instead of a clock: while nobody uses the provider nothing runs, and while somebody does
//! there is a fixed interval between two readings.

use std::time::{Duration, Instant, SystemTime};

/// Activity comes in bursts; the reading follows once the burst had time to count.
const SETTLE: Duration = Duration::from_secs(20);
/// Pause after the first, second, … failure in a row.
const BACKOFF: [Duration; 4] = [
    Duration::from_secs(5 * 60),
    Duration::from_secs(10 * 60),
    Duration::from_secs(20 * 60),
    Duration::from_secs(60 * 60),
];
/// Failures in a row that are tried again without a new reason.
const RETRIES: usize = 3;

/// When the next reading is due.
pub(super) struct Schedule {
    interval: Duration,
    due: Option<Instant>,
    earliest: Option<Instant>,
    failures: usize,
    /// The newest Codex activity the last reading knows about.
    covered: Option<SystemTime>,
}

impl Schedule {
    /// At least `interval` passes between two readings.
    pub(super) fn new(interval: Duration) -> Self {
        Self {
            interval,
            due: None,
            earliest: None,
            failures: 0,
            covered: None,
        }
    }

    pub(super) fn due(&self) -> Option<Instant> {
        self.due
    }

    /// Reads at `at`, or as soon as the interval allows. An earlier plan stays.
    pub(super) fn propose(&mut self, at: Instant) {
        let at = self.earliest.map_or(at, |earliest| at.max(earliest));
        self.due = Some(self.due.map_or(at, |due| due.min(at)));
    }

    pub(super) fn observe(&mut self, newest: Option<SystemTime>, now: Instant) {
        if newest > self.covered {
            self.propose(now + SETTLE);
        }
    }

    pub(super) fn started(&mut self, newest: Option<SystemTime>) {
        self.due = None;
        self.covered = newest;
    }

    pub(super) fn succeeded(&mut self, now: Instant) {
        self.failures = 0;
        self.earliest = Some(now + self.interval);
    }

    pub(super) fn failed(&mut self, now: Instant) {
        let pause = BACKOFF[self.failures.min(BACKOFF.len() - 1)];
        self.failures += 1;
        self.earliest = Some(now + pause);
        if self.failures <= RETRIES {
            self.propose(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);
    const INTERVAL: Duration = Duration::from_secs(5 * 60);

    #[test]
    fn nothing_is_read_without_new_activity() {
        let now = Instant::now();
        let seen = SystemTime::now();
        let mut schedule = Schedule::new(INTERVAL);
        schedule.observe(None, now);
        assert_eq!(schedule.due, None);
        schedule.observe(Some(seen), now);
        assert_eq!(schedule.due, Some(now + SETTLE));
        schedule.started(Some(seen));
        schedule.succeeded(now);
        // The same activity again, an hour later: idle Codex costs no process.
        schedule.observe(Some(seen), now + HOUR);
        assert_eq!(schedule.due, None);
    }

    #[test]
    fn constant_activity_keeps_the_interval() {
        let now = Instant::now();
        let mut seen = SystemTime::now();
        let mut schedule = Schedule::new(INTERVAL);
        schedule.started(Some(seen));
        schedule.succeeded(now);
        for second in 1..100 {
            seen += Duration::from_secs(1);
            schedule.observe(Some(seen), now + Duration::from_secs(second));
        }
        assert_eq!(schedule.due, Some(now + INTERVAL));
    }

    #[test]
    fn failures_wait_longer_and_stop_by_themselves() {
        let now = Instant::now();
        let mut schedule = Schedule::new(INTERVAL);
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
}
