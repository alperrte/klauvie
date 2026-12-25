//! Last reported plan limits and what was already announced about them. Only opaque account
//! keys, percentages and times are stored.

use std::time::{Duration, SystemTime};

use klauvie_domain::{
    Provider, UsageAccount, UsageChange, UsageLevel, UsageNotice, UsagePeriod, UsageReport,
    UsageSource, UsageWindow, UsedShare, same_reset,
};
use rusqlite::{Connection, params};

use crate::{
    Result, Storage, StorageError, WriteTransaction,
    values::{decode_provider, from_utc, provider, to_utc},
};

/// Accounts kept in total. One or two are usual; the one read longest ago makes room.
pub const MAX_USAGE_ACCOUNTS: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredUsageWindow {
    pub window: UsageWindow,
    pub read_at: SystemTime,
}

/// The last known limits of one account. A reading may be old: `read_at` says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageRecord {
    pub provider: Provider,
    pub account: UsageAccount,
    /// "Account N" of its provider, in first-seen order.
    pub ordinal: u32,
    pub read_at: SystemTime,
    /// Shortest window first.
    pub windows: Vec<StoredUsageWindow>,
}

/// A notice that a report caused, already stored so it is never raised twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaisedUsageNotice {
    pub id: i64,
    pub provider: Provider,
    pub ordinal: u32,
    pub window: UsageWindow,
    pub notice: UsageNotice,
}

impl Storage {
    /// Every stored account, the most recently read one of each provider first.
    pub fn usage(&self) -> Result<Vec<UsageRecord>> {
        let mut query = self.connection.prepare(
            "SELECT provider, account, ordinal, read_utc FROM usage_accounts
             ORDER BY provider, read_utc DESC, ordinal LIMIT ?1",
        )?;
        let mut rows = query.query([MAX_USAGE_ACCOUNTS as i64 + 1])?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            if records.len() == MAX_USAGE_ACCOUNTS {
                return Err(StorageError::InvalidSchema);
            }
            let provider = decode_provider(row.get(0)?)?;
            let account =
                UsageAccount::new(&row.get::<_, String>(1)?).ok_or(StorageError::InvalidSchema)?;
            records.push(UsageRecord {
                windows: windows(&self.connection, provider, &account)?,
                provider,
                account,
                ordinal: ordinal(row.get(2)?)?,
                read_at: from_utc(row.get(3)?)?,
            });
        }
        Ok(records)
    }

    /// Whether the user wants to be told about limits. The values are shown either way.
    pub fn usage_notices_enabled(&self) -> Result<bool> {
        notices_enabled(&self.connection)
    }

    /// Whether the user let Klauvie ask their Claude account for its limits. Off at first.
    pub fn reads_claude_account(&self) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT claude_account FROM usage_sources WHERE id = 1",
            [],
            |row| row.get(0),
        )?)
    }
}

impl WriteTransaction<'_> {
    pub fn set_reads_claude_account(&self, enabled: bool) -> Result<()> {
        if self.connection.execute(
            "UPDATE usage_sources SET claude_account = ?1 WHERE id = 1",
            [enabled],
        )? != 1
        {
            return Err(StorageError::InvalidSchema);
        }
        Ok(())
    }

    pub fn set_usage_notices(&self, enabled: bool) -> Result<()> {
        if self.connection.execute(
            "UPDATE usage_settings SET notices = ?1 WHERE id = 1",
            [enabled],
        )? != 1
        {
            return Err(StorageError::InvalidSchema);
        }
        Ok(())
    }

    /// Stores what is new in `report` and returns the notices it causes, each at most once per
    /// account and period. With notices switched off they count as announced but are not
    /// returned, so switching them on later replays nothing. Returns None when the report
    /// changed nothing.
    pub fn record_usage(&self, report: &UsageReport) -> Result<Option<Vec<RaisedUsageNotice>>> {
        let read = to_utc(report.read_at)?;
        let stored = windows(self.connection, report.provider, &report.account)?;
        let changes: Vec<_> = report
            .windows()
            .iter()
            .map(|next| {
                let known = stored
                    .iter()
                    .find(|known| known.window.period == next.period);
                let older = known.is_some_and(|known| known.read_at > report.read_at);
                let change = if older {
                    UsageChange::Stale
                } else {
                    let known = known.map(|known| &known.window);
                    UsageChange::between(known, next, report.source, report.read_at)
                };
                (next, change)
            })
            .collect();
        if changes
            .iter()
            .all(|(_, change)| *change == UsageChange::Stale)
        {
            return Ok(None);
        }
        let ordinal = self.touch_account(report.provider, &report.account, read)?;
        if report.source == UsageSource::Account {
            for known in &stored {
                let period = known.window.period;
                let reported = report.windows().iter().any(|next| next.period == period);
                if !reported && known.read_at <= report.read_at && !awaits_renewal(known, report) {
                    self.connection.execute(
                        "DELETE FROM usage_windows
                         WHERE provider = ?1 AND account = ?2 AND period_minutes = ?3",
                        params![
                            provider(report.provider),
                            report.account.as_str(),
                            period.minutes()
                        ],
                    )?;
                }
            }
        }
        let enabled = notices_enabled(self.connection)?;
        let mut raised = Vec::new();
        for (next, change) in changes {
            if change == UsageChange::Stale {
                continue;
            }
            let (announced, warned_before) = self.announced(report, next, change, read)?;
            self.connection.execute(
                "INSERT INTO usage_windows VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (provider, account, period_minutes) DO UPDATE SET
                     used = excluded.used, resets_utc = excluded.resets_utc,
                     read_utc = excluded.read_utc",
                params![
                    provider(report.provider),
                    report.account.as_str(),
                    next.period.minutes(),
                    next.used.hundredths(),
                    next.resets_at.map(to_utc).transpose()?,
                    read,
                ],
            )?;
            let Some(notice) = UsageNotice::decide(change, next, announced, warned_before) else {
                continue;
            };
            self.connection.execute(
                "INSERT INTO usage_notices
                     (provider, account, period_minutes, kind, resets_utc, created_utc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    provider(report.provider),
                    report.account.as_str(),
                    next.period.minutes(),
                    notice_code(notice),
                    next.resets_at.map(to_utc).transpose()?,
                    read,
                ],
            )?;
            if enabled {
                raised.push(RaisedUsageNotice {
                    id: self.connection.last_insert_rowid(),
                    provider: report.provider,
                    ordinal,
                    window: *next,
                    notice,
                });
            }
        }
        Ok(Some(raised))
    }

    /// The highest level announced for the period of `next`, and whether the period before it
    /// had one.
    fn announced(
        &self,
        report: &UsageReport,
        next: &UsageWindow,
        change: UsageChange,
        read: i64,
    ) -> Result<(Option<UsageLevel>, bool)> {
        // Notices of this and the previous period lie within two period lengths.
        let reach = next
            .period
            .duration()
            .saturating_mul(2)
            .saturating_add(Duration::from_secs(60 * 60));
        let since = read.saturating_sub(i64::try_from(reach.as_micros()).unwrap_or(i64::MAX));
        let mut query = self.connection.prepare_cached(
            "SELECT kind, resets_utc, created_utc FROM usage_notices
             WHERE provider = ?1 AND account = ?2 AND period_minutes = ?3 AND created_utc >= ?4
             ORDER BY id DESC LIMIT 64",
        )?;
        let mut rows = query.query(params![
            provider(report.provider),
            report.account.as_str(),
            next.period.minutes(),
            since
        ])?;
        let (mut announced, mut before) = (None, false);
        while let Some(row) = rows.next()? {
            let Some(level) = decode_level(row.get(0)?)? else {
                continue;
            };
            let resets = row.get::<_, Option<i64>>(1)?.map(from_utc).transpose()?;
            let created = from_utc(row.get(2)?)?;
            // Without a reset time a period cannot be recognised; then one notice per level
            // and period length is the limit.
            let undated = resets.is_none()
                && created
                    .checked_add(next.period.duration())
                    .is_some_and(|end| end > report.read_at);
            if same_reset(resets, next.resets_at) && (resets.is_some() || undated) {
                announced = announced.max(Some(level));
            } else {
                before = true;
            }
        }
        Ok((announced, before && change == UsageChange::Renewed))
    }

    fn touch_account(&self, owner: Provider, account: &UsageAccount, read: i64) -> Result<u32> {
        self.connection.execute(
            "INSERT INTO usage_accounts (provider, account, ordinal, read_utc)
             SELECT ?1, ?2, coalesce(max(ordinal), 0) + 1, ?3 FROM usage_accounts WHERE provider = ?1
             ON CONFLICT (provider, account) DO UPDATE SET
                 read_utc = max(usage_accounts.read_utc, excluded.read_utc)",
            params![provider(owner), account.as_str(), read],
        )?;
        self.connection.execute(
            "DELETE FROM usage_accounts WHERE rowid IN (
                 SELECT rowid FROM usage_accounts
                 WHERE NOT (provider = ?1 AND account = ?2)
                 ORDER BY read_utc DESC, rowid DESC LIMIT -1 OFFSET ?3)",
            params![
                provider(owner),
                account.as_str(),
                MAX_USAGE_ACCOUNTS as i64 - 1
            ],
        )?;
        ordinal(self.connection.query_row(
            "SELECT ordinal FROM usage_accounts WHERE provider = ?1 AND account = ?2",
            params![provider(owner), account.as_str()],
            |row| row.get(0),
        )?)
    }
}

/// A provider can leave a window out between its reset and the next period. The ended reading
/// stays for one more period length, because only a comparison with it can confirm a renewal.
fn awaits_renewal(known: &StoredUsageWindow, report: &UsageReport) -> bool {
    known.window.resets_at.is_some_and(|ended| {
        report
            .read_at
            .duration_since(ended)
            .is_ok_and(|since| since < known.window.period.duration())
    })
}

/// Removes limits and notices that retention no longer covers.
pub(crate) fn expire(connection: &Connection, cutoff: i64) -> Result<()> {
    connection.execute("DELETE FROM usage_accounts WHERE read_utc <= ?1", [cutoff])?;
    connection.execute(
        "DELETE FROM usage_notices WHERE created_utc <= ?1",
        [cutoff],
    )?;
    Ok(())
}

fn windows(
    connection: &Connection,
    owner: Provider,
    account: &UsageAccount,
) -> Result<Vec<StoredUsageWindow>> {
    let mut query = connection.prepare_cached(
        "SELECT period_minutes, used, resets_utc, read_utc FROM usage_windows
         WHERE provider = ?1 AND account = ?2 ORDER BY period_minutes",
    )?;
    let mut rows = query.query(params![provider(owner), account.as_str()])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let period = u32::try_from(row.get::<_, i64>(0)?)
            .ok()
            .and_then(UsagePeriod::from_minutes)
            .ok_or(StorageError::InvalidSchema)?;
        let used = u16::try_from(row.get::<_, i64>(1)?)
            .ok()
            .and_then(UsedShare::from_hundredths)
            .ok_or(StorageError::InvalidSchema)?;
        result.push(StoredUsageWindow {
            window: UsageWindow {
                period,
                used,
                resets_at: row.get::<_, Option<i64>>(2)?.map(from_utc).transpose()?,
            },
            read_at: from_utc(row.get(3)?)?,
        });
    }
    Ok(result)
}

fn notices_enabled(connection: &Connection) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT notices FROM usage_settings WHERE id = 1",
        [],
        |row| row.get(0),
    )?)
}

fn ordinal(value: i64) -> Result<u32> {
    u32::try_from(value).map_err(|_| StorageError::InvalidSchema)
}

fn notice_code(notice: UsageNotice) -> i64 {
    match notice {
        UsageNotice::Renewed => 0,
        UsageNotice::Reached(UsageLevel::SeventyFive) => 75,
        UsageNotice::Reached(UsageLevel::Ninety) => 90,
        UsageNotice::Reached(UsageLevel::Exhausted) => 100,
    }
}

/// None for a renewal, which is not a level.
fn decode_level(code: i64) -> Result<Option<UsageLevel>> {
    Ok(Some(match code {
        0 => return Ok(None),
        75 => UsageLevel::SeventyFive,
        90 => UsageLevel::Ninety,
        100 => UsageLevel::Exhausted,
        _ => return Err(StorageError::InvalidSchema),
    }))
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;

    const HOUR: u64 = 3_600;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
    }

    fn account(seed: u8) -> UsageAccount {
        UsageAccount::new(&format!("{seed:064x}")).unwrap()
    }

    fn window(period: UsagePeriod, percent: f64, resets: u64, read: u64) -> UsageWindow {
        let used = UsedShare::from_percent(percent).unwrap();
        UsageWindow::new(period, used, Some(at(resets)), at(read)).unwrap()
    }

    fn report(seed: u8, source: UsageSource, read: u64, windows: Vec<UsageWindow>) -> UsageReport {
        UsageReport::new(Provider::Claude, account(seed), source, at(read), windows).unwrap()
    }

    /// One five-hour reading from a session.
    fn five(percent: f64, resets: u64, read: u64) -> UsageReport {
        let window = window(UsagePeriod::FIVE_HOURS, percent, resets, read);
        report(1, UsageSource::Session, read, vec![window])
    }

    fn open() -> (tempfile::TempDir, Storage) {
        let root = tempfile::tempdir().unwrap();
        let storage = Storage::open(root.path().join("private")).unwrap();
        (root, storage)
    }

    fn record(storage: &mut Storage, report: &UsageReport) -> Option<Vec<UsageNotice>> {
        storage
            .transaction(|tx| tx.record_usage(report))
            .unwrap()
            .map(|raised| raised.into_iter().map(|raised| raised.notice).collect())
    }

    const SEVENTY_FIVE: UsageNotice = UsageNotice::Reached(UsageLevel::SeventyFive);
    const NINETY: UsageNotice = UsageNotice::Reached(UsageLevel::Ninety);
    const EXHAUSTED: UsageNotice = UsageNotice::Reached(UsageLevel::Exhausted);

    #[test]
    fn each_level_is_raised_once_per_period_and_survives_a_restart() {
        let (root, mut storage) = open();
        assert_eq!(record(&mut storage, &five(40.0, 5 * HOUR, 0)), Some(vec![]));
        assert_eq!(
            record(&mut storage, &five(76.0, 5 * HOUR, 60)),
            Some(vec![SEVENTY_FIVE])
        );
        drop(storage);
        let mut storage = Storage::open(root.path().join("private")).unwrap();
        // The reset time moves by seconds; it is still the same period.
        assert_eq!(
            record(&mut storage, &five(77.0, 5 * HOUR + 30, 120)),
            Some(vec![])
        );
        assert_eq!(
            record(&mut storage, &five(100.0, 5 * HOUR, 180)),
            Some(vec![EXHAUSTED])
        );
        assert_eq!(
            record(&mut storage, &five(100.0, 5 * HOUR, 240)),
            Some(vec![])
        );
    }

    #[test]
    fn an_older_copy_from_an_idle_session_changes_nothing() {
        let (_root, mut storage) = open();
        record(&mut storage, &five(60.0, 5 * HOUR, 0));
        let before = storage.usage().unwrap();
        assert_eq!(record(&mut storage, &five(20.0, 5 * HOUR, 60)), None);
        assert_eq!(storage.usage().unwrap(), before);
    }

    #[test]
    fn renewal_is_raised_once_and_only_after_a_warning() {
        let (_root, mut storage) = open();
        record(&mut storage, &five(95.0, 5 * HOUR, 0));
        let next = five(1.0, 11 * HOUR, 6 * HOUR);
        assert_eq!(
            record(&mut storage, &next),
            Some(vec![UsageNotice::Renewed])
        );
        assert_eq!(
            record(&mut storage, &five(2.0, 11 * HOUR, 6 * HOUR + 60)),
            Some(vec![])
        );
        // The new period starts its own levels.
        assert_eq!(
            record(&mut storage, &five(91.0, 11 * HOUR, 7 * HOUR)),
            Some(vec![NINETY])
        );

        let (_root, mut quiet) = open();
        record(&mut quiet, &five(30.0, 5 * HOUR, 0));
        assert_eq!(record(&mut quiet, &next), Some(vec![]));
    }

    const BOTH: [Provider; 2] = [Provider::Claude, Provider::Codex];

    /// One account reading. A window without a reset time is one that is not running.
    fn asked(
        provider: Provider,
        seed: u8,
        read: u64,
        windows: &[(UsagePeriod, f64, Option<u64>)],
    ) -> UsageReport {
        let windows = windows
            .iter()
            .map(|(period, percent, resets)| {
                let used = UsedShare::from_percent(*percent).unwrap();
                UsageWindow::new(*period, used, resets.map(at), at(read)).unwrap()
            })
            .collect();
        let source = UsageSource::Account;
        UsageReport::new(provider, account(seed), source, at(read), windows).unwrap()
    }

    #[test]
    fn a_window_left_out_after_its_reset_is_still_renewed_after_a_restart() {
        const FIVE: UsagePeriod = UsagePeriod::FIVE_HOURS;
        const WEEK: UsagePeriod = UsagePeriod::WEEK;
        let day = 24 * HOUR;
        for provider in BOTH {
            for (ended, other, end) in [(FIVE, WEEK, 4 * HOUR), (WEEK, FIVE, 6 * day)] {
                let (root, mut storage) = open();
                let other_end = |read| Some(read + 2 * HOUR);
                let warned = [(ended, 95.0, Some(end)), (other, 10.0, other_end(0))];
                assert_eq!(
                    record(&mut storage, &asked(provider, 1, 0, &warned)),
                    Some(vec![NINETY])
                );
                // The provider still names the ended window, which is then no valid reading.
                let read = end + 60;
                let without = [(other, 11.0, other_end(read))];
                assert_eq!(
                    record(&mut storage, &asked(provider, 1, read, &without)),
                    Some(vec![]),
                    "time alone renews nothing"
                );
                drop(storage);
                let mut storage = Storage::open(root.path().join("private")).unwrap();
                let read = end + 600;
                let resets = Some(end + ended.duration().as_secs());
                let next = [(ended, 1.0, resets), (other, 12.0, other_end(read))];
                // Another account's new period says nothing about this one.
                assert_eq!(
                    record(&mut storage, &asked(provider, 2, read, &next)),
                    Some(vec![])
                );
                assert_eq!(
                    record(&mut storage, &asked(provider, 1, read, &next)),
                    Some(vec![UsageNotice::Renewed])
                );
                assert_eq!(
                    record(&mut storage, &asked(provider, 1, read, &next)),
                    Some(vec![]),
                    "a duplicate"
                );
                assert_eq!(
                    record(&mut storage, &asked(provider, 1, 30, &warned)),
                    None,
                    "a late, older answer"
                );
            }
        }
    }

    #[test]
    fn an_idle_account_is_told_about_its_renewal_once() {
        for provider in BOTH {
            for period in [UsagePeriod::FIVE_HOURS, UsagePeriod::WEEK] {
                let (_root, mut storage) = open();
                let end = 4 * HOUR;
                let mut read = |read, percent, resets| {
                    let report = asked(provider, 1, read, &[(period, percent, resets)]);
                    record(&mut storage, &report)
                };
                assert_eq!(read(0, 100.0, Some(end)), Some(vec![EXHAUSTED]));
                assert_eq!(read(end + 30, 100.0, None), None, "the ended period");
                assert_eq!(
                    read(end + 60, 0.0, None),
                    Some(vec![UsageNotice::Renewed]),
                    "no window is running"
                );
                assert_eq!(read(end + 400, 0.0, None), Some(vec![]));
                assert_eq!(read(end + 800, 1.0, Some(end + 5 * HOUR)), Some(vec![]));
            }
        }
    }

    #[test]
    fn an_account_window_that_stays_away_or_was_not_over_is_removed() {
        let five = |resets| (UsagePeriod::FIVE_HOURS, 50.0, Some(resets));
        let week = (UsagePeriod::WEEK, 10.0, Some(100 * HOUR));
        let kept = |read| {
            let (_root, mut storage) = open();
            let first = asked(Provider::Claude, 1, HOUR, &[five(5 * HOUR), week]);
            record(&mut storage, &first);
            record(&mut storage, &asked(Provider::Claude, 1, read, &[week]));
            storage.usage().unwrap()[0].windows.len()
        };
        assert_eq!(kept(2 * HOUR), 1, "another plan");
        assert_eq!(kept(5 * HOUR), 2);
        assert_eq!(kept(10 * HOUR), 1, "a whole period without it");
    }

    #[test]
    fn switching_sign_ins_back_and_forth_repeats_no_notice() {
        let (_root, mut storage) = open();
        let first = |read| five(92.0, 5 * HOUR, read);
        let second = |read| five(80.0, 3 * HOUR, read);
        assert_eq!(record(&mut storage, &first(0)), Some(vec![NINETY]));
        assert_eq!(record(&mut storage, &second(60)), Some(vec![SEVENTY_FIVE]));
        assert_eq!(record(&mut storage, &first(120)), Some(vec![]));
        assert_eq!(record(&mut storage, &second(180)), Some(vec![]));
    }

    #[test]
    fn switched_off_notices_are_not_replayed_when_switched_on() {
        let (_root, mut storage) = open();
        assert!(storage.usage_notices_enabled().unwrap());
        storage
            .transaction(|tx| tx.set_usage_notices(false))
            .unwrap();
        assert!(!storage.usage_notices_enabled().unwrap());
        assert_eq!(record(&mut storage, &five(92.0, 5 * HOUR, 0)), Some(vec![]));
        storage
            .transaction(|tx| tx.set_usage_notices(true))
            .unwrap();
        assert_eq!(
            record(&mut storage, &five(93.0, 5 * HOUR, 60)),
            Some(vec![])
        );
        assert_eq!(
            record(&mut storage, &five(100.0, 5 * HOUR, 120)),
            Some(vec![EXHAUSTED])
        );
    }

    #[test]
    fn accounts_stay_apart_and_only_an_account_reading_removes_a_window() {
        let (_root, mut storage) = open();
        let both = |read| {
            vec![
                window(UsagePeriod::FIVE_HOURS, 10.0, 5 * HOUR, read),
                window(UsagePeriod::WEEK, 50.0, 100 * HOUR, read),
            ]
        };
        record(&mut storage, &report(1, UsageSource::Session, 0, both(0)));
        record(&mut storage, &report(2, UsageSource::Account, 60, both(60)));
        let usage = storage.usage().unwrap();
        assert_eq!(usage.len(), 2);
        assert_eq!((usage[0].ordinal, usage[1].ordinal), (2, 1), "newest first");

        let weekly = |read| vec![window(UsagePeriod::WEEK, 51.0, 100 * HOUR, read)];
        record(
            &mut storage,
            &report(1, UsageSource::Session, 120, weekly(120)),
        );
        record(
            &mut storage,
            &report(2, UsageSource::Account, 120, weekly(120)),
        );
        let count = |ordinal| {
            let usage = storage.usage().unwrap();
            let found = usage.iter().find(|record| record.ordinal == ordinal);
            found.unwrap().windows.len()
        };
        assert_eq!((count(1), count(2)), (2, 1));
    }

    #[test]
    fn accounts_are_bounded_and_old_ones_expire() {
        let (_root, mut storage) = open();
        for seed in 0..=MAX_USAGE_ACCOUNTS as u8 {
            let read = u64::from(seed) * 60;
            let window = window(UsagePeriod::FIVE_HOURS, 80.0, 5 * HOUR, read);
            record(
                &mut storage,
                &report(seed, UsageSource::Account, read, vec![window]),
            );
        }
        let usage = storage.usage().unwrap();
        assert_eq!(usage.len(), MAX_USAGE_ACCOUNTS);
        assert!(usage.iter().all(|record| record.account != account(0)));

        let later = at(8 * 24 * HOUR);
        storage.retention_step(later, crate::CLEANUP_CHUNK).unwrap();
        assert!(storage.usage().unwrap().is_empty());
        let notices: i64 = storage
            .connection
            .query_row("SELECT count(*) FROM usage_notices", [], |row| row.get(0))
            .unwrap();
        assert_eq!(notices, 0);
    }
}
