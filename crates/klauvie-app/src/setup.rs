//! Changes to a provider's own settings file, in two steps: a plan the user is shown, and the
//! confirmation of exactly that plan. A plan writes nothing, works once and expires. It holds
//! the bytes it was made from, so a file that changed since is refused instead of overwritten.

use std::time::{Duration, Instant};

use klauvie_domain::Provider;
use klauvie_integrations::{Action, Configuration, HookPlan};

use crate::{
    AppError, SetupProblem,
    dto::{SetupKind, SetupPlanView},
    mapping::provider_view,
    trust,
};

/// A plan left unconfirmed for longer describes a file nobody is looking at any more.
pub const PLAN_VALIDITY: Duration = Duration::from_secs(10 * 60);

struct Pending {
    id: u32,
    configuration: Configuration,
    plan: HookPlan,
    prepared: Instant,
}

/// At most one plan waits for its answer: the one the open dialog shows.
#[derive(Default)]
pub struct Setup {
    last_id: u32,
    pending: Option<Pending>,
}

impl Setup {
    pub fn plan(
        &mut self,
        configuration: Configuration,
        kind: SetupKind,
        discovered: &[Configuration],
    ) -> Result<SetupPlanView, AppError> {
        self.plan_with(configuration, kind, discovered, &trust::forwarder())
    }

    fn plan_with(
        &mut self,
        configuration: Configuration,
        kind: SetupKind,
        discovered: &[Configuration],
        forwarder: &std::path::Path,
    ) -> Result<SetupPlanView, AppError> {
        self.pending = None;
        let overlapping: Vec<Configuration> = discovered
            .iter()
            .filter(|other| other.provider == configuration.provider && **other != configuration)
            .cloned()
            .collect();
        let plan = match kind {
            SetupKind::RepairHooks => {
                HookPlan::prepare(&configuration, Action::Repair, forwarder, &overlapping)?
            }
        };
        if !plan.changes_file() {
            return Err(problem(SetupProblem::NothingToChange));
        }
        self.last_id = self.last_id.wrapping_add(1);
        let names = |events: &[&str]| events.iter().map(|event| (*event).to_owned()).collect();
        let view = SetupPlanView {
            plan_id: self.last_id,
            kind,
            provider: provider_view(configuration.provider),
            file: trust::shown_directory(&plan.target().display().to_string()),
            added: names(&plan.changes().added),
            updated: names(&plan.changes().updated),
            keeps_backup: plan.keeps_backup(),
            provider_review_required: configuration.provider == Provider::Codex,
        };
        self.pending = Some(Pending {
            id: self.last_id,
            configuration,
            plan,
            prepared: Instant::now(),
        });
        Ok(view)
    }

    /// Applies the plan with this id and returns the configuration it changed. The plan is used
    /// up either way: after a failure the user is shown a new one.
    pub fn apply(&mut self, id: u32) -> Result<Configuration, AppError> {
        let pending = self
            .pending
            .take_if(|pending| pending.id == id)
            .filter(|pending| pending.prepared.elapsed() < PLAN_VALIDITY)
            .ok_or(problem(SetupProblem::Expired))?;
        // Sent only by the confirm button of the dialog that showed this plan.
        let user_approved = true;
        pending.plan.apply(user_approved)?;
        Ok(pending.configuration)
    }
}

fn problem(reason: SetupProblem) -> AppError {
    AppError::Setup { reason }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use klauvie_integrations::Scope;

    use super::*;

    struct Fixture {
        _root: tempfile::TempDir,
        configuration: Configuration,
        forwarder: PathBuf,
    }

    fn fixture(provider: Provider, folder: &str) -> Fixture {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join(folder);
        fs::create_dir(&directory).unwrap();
        let forwarder = root.path().join("klauvie-hook.exe");
        fs::write(&forwarder, b"synthetic forwarder path").unwrap();
        Fixture {
            configuration: Configuration::from_directory(provider, Scope::User, &directory)
                .unwrap(),
            forwarder,
            _root: root,
        }
    }

    fn plan(setup: &mut Setup, f: &Fixture) -> Result<SetupPlanView, AppError> {
        setup.plan_with(
            f.configuration.clone(),
            SetupKind::RepairHooks,
            std::slice::from_ref(&f.configuration),
            &f.forwarder,
        )
    }

    #[test]
    fn a_plan_changes_nothing_until_it_is_confirmed_and_works_once() {
        let f = fixture(Provider::Claude, ".claude");
        let path = f.configuration.hooks_path();
        let original = br#"{"model":"opus","hooks":{"Stop":[{"hooks":[{"type":"command","command":"mine"}]}]}}"#;
        fs::write(&path, original).unwrap();
        let mut setup = Setup::default();
        let view = plan(&mut setup, &f).unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(view.added.iter().any(|event| event == "SubagentStop"));
        assert!(view.updated.is_empty() && view.keeps_backup);
        assert!(!view.provider_review_required);

        assert_eq!(setup.apply(view.plan_id), Ok(f.configuration.clone()));
        let written: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(written["model"], "opus");
        assert_eq!(written["hooks"]["Stop"][0]["hooks"][0]["command"], "mine");
        assert_eq!(written["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(
            setup.apply(view.plan_id),
            Err(problem(SetupProblem::Expired))
        );
        assert_eq!(
            plan(&mut setup, &f),
            Err(problem(SetupProblem::NothingToChange))
        );
    }

    #[test]
    fn a_file_changed_after_the_question_is_not_overwritten() {
        let f = fixture(Provider::Codex, ".codex");
        let path = f.configuration.hooks_path();
        fs::write(&path, b"{}").unwrap();
        let mut setup = Setup::default();
        let view = plan(&mut setup, &f).unwrap();
        assert!(view.provider_review_required);
        fs::write(&path, br#"{"hooks":{}}"#).unwrap();
        assert_eq!(
            setup.apply(view.plan_id),
            Err(problem(SetupProblem::Changed))
        );
        assert_eq!(fs::read(&path).unwrap(), br#"{"hooks":{}}"#);
    }

    #[test]
    fn only_the_latest_recent_plan_can_be_confirmed() {
        let f = fixture(Provider::Claude, ".claude");
        let mut setup = Setup::default();
        let first = plan(&mut setup, &f).unwrap();
        assert!(!first.keeps_backup, "there is no file to back up");
        let second = plan(&mut setup, &f).unwrap();
        assert_ne!(first.plan_id, second.plan_id);
        assert_eq!(
            setup.apply(first.plan_id),
            Err(problem(SetupProblem::Expired))
        );
        // The wrong id did not use up the plan the dialog shows, but time does.
        setup.pending.as_mut().unwrap().prepared = Instant::now()
            .checked_sub(PLAN_VALIDITY)
            .expect("the clock is past the validity period");
        assert_eq!(
            setup.apply(second.plan_id),
            Err(problem(SetupProblem::Expired))
        );
        assert!(!f.configuration.hooks_path().exists());
    }

    #[test]
    fn unreadable_settings_and_a_missing_forwarder_are_typed_problems() {
        let mut f = fixture(Provider::Claude, ".claude");
        fs::write(f.configuration.hooks_path(), b"{ not json").unwrap();
        let mut setup = Setup::default();
        assert_eq!(
            plan(&mut setup, &f),
            Err(problem(SetupProblem::InvalidSettings))
        );
        fs::write(f.configuration.hooks_path(), b"{}").unwrap();
        f.forwarder = f.forwarder.with_file_name("missing.exe");
        assert_eq!(
            plan(&mut setup, &f),
            Err(problem(SetupProblem::ForwarderMissing))
        );
    }
}
