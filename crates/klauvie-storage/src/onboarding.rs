//! The one row that says how far the first setup came. The rules are in `klauvie-domain`.

use std::time::SystemTime;

use klauvie_domain::{
    InvalidOnboardingAction, Onboarding, OnboardingAction, OnboardingStatus, OnboardingStep,
    OnboardingSteps,
};
use rusqlite::{Connection, params};

use crate::{
    Result, Storage, StorageError, WriteTransaction,
    values::{decode_onboarding_status, from_utc, onboarding_status, to_utc},
};

impl Storage {
    pub fn onboarding(&self) -> Result<Onboarding> {
        read(&self.connection)
    }
}

impl WriteTransaction<'_> {
    /// Applies `action` to the stored progress. The inner error is a request that does not fit
    /// it; the row then stays as it was.
    pub fn change_onboarding(
        &self,
        action: OnboardingAction,
        at: SystemTime,
    ) -> Result<std::result::Result<Onboarding, InvalidOnboardingAction>> {
        let next = match read(self.connection)?.apply(action, at) {
            Ok(next) => next,
            Err(rejected) => return Ok(Err(rejected)),
        };
        let skipped = next
            .skipped
            .iter()
            .fold(0, |bits, step| bits | 1 << step_code(step));
        if self.connection.execute(
            "UPDATE onboarding SET status = ?1, step = ?2, skipped_steps = ?3,
                 flow_version = ?4, started_utc = ?5, finished_utc = ?6 WHERE id = 1",
            params![
                onboarding_status(next.status),
                step_code(next.step),
                skipped,
                next.flow,
                next.started_at.map(to_utc).transpose()?,
                next.finished_at.map(to_utc).transpose()?,
            ],
        )? != 1
        {
            return Err(StorageError::InvalidSchema);
        }
        Ok(Ok(next))
    }
}

/// Marks a database that was just created. An upgraded one keeps "not required".
pub(crate) fn mark_new_installation(connection: &Connection) -> Result<()> {
    connection.execute(
        "UPDATE onboarding SET status = ?1 WHERE id = 1",
        [onboarding_status(OnboardingStatus::NotStarted)],
    )?;
    Ok(())
}

fn read(connection: &Connection) -> Result<Onboarding> {
    connection
        .query_row(
            "SELECT status, step, skipped_steps, flow_version, started_utc, finished_utc
         FROM onboarding WHERE id = 1",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get::<_, i64>(2)?,
                    row.get(3)?,
                    row.get::<_, Option<i64>>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                ))
            },
        )
        .map_err(StorageError::from)
        .and_then(|(status, step, skipped, flow, started, finished)| {
            Ok(Onboarding {
                status: decode_onboarding_status(status)?,
                step: decode_step(step),
                skipped: OnboardingStep::ALL
                    .into_iter()
                    .filter(|step| skipped & (1 << step_code(*step)) != 0)
                    .collect::<OnboardingSteps>(),
                flow,
                started_at: started.map(from_utc).transpose()?,
                finished_at: finished.map(from_utc).transpose()?,
            })
        })
}

/// Codes are stored, so a step keeps its number even when a later flow reorders the steps.
const fn step_code(step: OnboardingStep) -> i64 {
    match step {
        OnboardingStep::Welcome => 1,
        OnboardingStep::Preferences => 2,
        OnboardingStep::Providers => 3,
        OnboardingStep::Connections => 4,
        OnboardingStep::ProviderApproval => 5,
        OnboardingStep::Verification => 6,
        OnboardingStep::Celebration => 7,
    }
}

/// A step this build does not know starts the flow over instead of failing the database.
fn decode_step(code: i64) -> OnboardingStep {
    OnboardingStep::ALL
        .into_iter()
        .find(|step| step_code(*step) == code)
        .unwrap_or(OnboardingStep::Welcome)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use klauvie_domain::{ConfigurationId, ONBOARDING_FLOW, Provider};

    use super::*;
    use crate::{ForgetScope, PanelTrustRecord, RetentionDays};

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
    }

    fn change(
        storage: &mut Storage,
        action: OnboardingAction,
    ) -> std::result::Result<Onboarding, InvalidOnboardingAction> {
        storage
            .transaction(|tx| tx.change_onboarding(action, at(0)))
            .unwrap()
    }

    #[test]
    fn a_new_database_starts_the_setup_and_reopening_keeps_every_step() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("private");
        let mut storage = Storage::open(&path).unwrap();
        let first = storage.onboarding().unwrap();
        assert_eq!(first.status, OnboardingStatus::NotStarted);
        assert_eq!(first.flow, ONBOARDING_FLOW);

        let mut expected = change(&mut storage, OnboardingAction::Start).unwrap();
        for step in OnboardingStep::ALL {
            drop(storage);
            storage = Storage::open(&path).unwrap();
            assert_eq!(storage.onboarding().unwrap(), expected);
            assert_eq!(expected.step, step);
            let action = match step {
                OnboardingStep::Celebration => OnboardingAction::Complete,
                OnboardingStep::Connections => OnboardingAction::SkipStep { from: step },
                _ => OnboardingAction::Advance { from: step },
            };
            expected = change(&mut storage, action).unwrap();
        }
        drop(storage);
        let storage = Storage::open(&path).unwrap();
        let last = storage.onboarding().unwrap();
        assert_eq!(last, expected);
        assert_eq!(last.status, OnboardingStatus::Completed);
        assert!(last.skipped.contains(OnboardingStep::Connections));
    }

    #[test]
    fn a_rejected_action_changes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(root.path().join("private")).unwrap();
        change(&mut storage, OnboardingAction::Start).unwrap();
        let before = storage.onboarding().unwrap();
        for action in [
            OnboardingAction::Complete,
            OnboardingAction::Advance {
                from: OnboardingStep::Connections,
            },
        ] {
            assert_eq!(change(&mut storage, action), Err(InvalidOnboardingAction));
            assert_eq!(storage.onboarding().unwrap(), before);
        }
    }

    #[test]
    fn restarting_the_setup_and_clearing_history_leave_each_other_alone() {
        let root = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(root.path().join("private")).unwrap();
        let trust = PanelTrustRecord {
            provider: Provider::Claude,
            configuration: ConfigurationId::new(&"a".repeat(64)).unwrap(),
            scope: 1,
            surface: 1,
            capabilities: 1,
            contract_version: 1,
            approved_at: at(1),
            directory: r"C:\fixture\.claude".into(),
        };
        storage
            .transaction(|tx| {
                tx.upsert_panel_trust(&trust)?;
                tx.set_retention_days(RetentionDays::Thirty)?;
                tx.set_usage_notices(false)
            })
            .unwrap();
        change(&mut storage, OnboardingAction::Start).unwrap();
        change(&mut storage, OnboardingAction::SkipAll).unwrap();
        change(&mut storage, OnboardingAction::Restart).unwrap();
        assert_eq!(storage.retention_days().unwrap(), RetentionDays::Thirty);
        assert!(!storage.usage_notices_enabled().unwrap());
        assert_eq!(storage.panel_trust().unwrap(), [trust]);

        let before = storage.onboarding().unwrap();
        let run = storage.begin_clear_activity().unwrap();
        storage
            .clear_activity_step(run, crate::CLEANUP_CHUNK)
            .unwrap();
        let scope: ForgetScope = storage.begin_forget_history().unwrap();
        storage
            .forget_step(&scope, &[], crate::CLEANUP_CHUNK)
            .unwrap();
        storage
            .retention_step(at(400 * 24 * 3_600), crate::CLEANUP_CHUNK)
            .unwrap();
        assert_eq!(storage.onboarding().unwrap(), before);
    }

    #[test]
    fn progress_of_another_flow_is_read_and_a_broken_row_is_reported() {
        let root = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(root.path().join("private")).unwrap();
        change(&mut storage, OnboardingAction::Start).unwrap();
        // A step and a skipped step this build does not know.
        storage
            .connection
            .execute_batch("UPDATE onboarding SET step = 40, skipped_steps = (1 << 40) | (1 << 2)")
            .unwrap();
        let read = storage.onboarding().unwrap();
        assert_eq!(read.step, OnboardingStep::Welcome);
        assert_eq!(
            read.skipped.iter().collect::<Vec<_>>(),
            [OnboardingStep::Preferences]
        );
        for invalid in [
            "UPDATE onboarding SET status = 5",
            "UPDATE onboarding SET step = 0",
            "UPDATE onboarding SET flow_version = 0",
            "UPDATE onboarding SET status = 2",
            "UPDATE onboarding SET started_utc = NULL",
            "UPDATE onboarding SET finished_utc = 1",
            "INSERT INTO onboarding VALUES (2, 4, 1, 0, 1, NULL, NULL)",
        ] {
            assert!(
                storage.connection.execute(invalid, []).is_err(),
                "{invalid}"
            );
        }
        storage
            .connection
            .execute("DELETE FROM onboarding", [])
            .unwrap();
        assert_eq!(storage.onboarding(), Err(StorageError::InvalidSchema));
        let changed =
            storage.transaction(|tx| tx.change_onboarding(OnboardingAction::Start, at(0)));
        assert_eq!(changed, Err(StorageError::InvalidSchema));
    }
}
