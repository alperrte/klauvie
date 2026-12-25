//! Changes to a provider's own folder, in two steps: a plan the user is shown, and the
//! confirmation of exactly that plan. A plan writes nothing, works once and expires. It holds
//! the bytes it was made from, so a file that changed since is refused instead of overwritten.

use std::time::{Duration, Instant};

use klauvie_domain::Provider;
use klauvie_integrations::{
    Action, Configuration, HookError, HookPlan, LimitsPluginAction, LimitsPluginPlan,
    StatusLineAction, StatusLinePlan,
};

use crate::{
    AppError, SetupProblem,
    dto::{SetupKind, SetupPlanView},
    mapping::provider_view,
    trust,
};

/// A plan left unconfirmed for longer describes a file nobody is looking at any more.
pub const PLAN_VALIDITY: Duration = Duration::from_secs(10 * 60);

/// Each is a separate decision of the user, also where two of them change the same file.
enum Plan {
    Hooks(HookPlan),
    StatusLine(StatusLinePlan),
    LimitsPlugin(LimitsPluginPlan),
}

impl Plan {
    fn changes_file(&self) -> bool {
        match self {
            Self::Hooks(plan) => plan.changes_file(),
            Self::StatusLine(plan) => plan.changes_file(),
            Self::LimitsPlugin(plan) => plan.changes_file(),
        }
    }

    fn view(&self, plan_id: u32, kind: SetupKind, provider: Provider) -> SetupPlanView {
        let names = |events: &[&str]| events.iter().map(|event| (*event).to_owned()).collect();
        let (target, keeps_backup) = match self {
            Self::Hooks(plan) => (plan.target(), plan.keeps_backup()),
            Self::StatusLine(plan) => (plan.target(), plan.keeps_backup()),
            Self::LimitsPlugin(plan) => (plan.target(), false),
        };
        let mut view = SetupPlanView {
            plan_id,
            kind,
            provider: provider_view(provider),
            file: trust::shown_directory(&target.display().to_string()),
            added: Vec::new(),
            updated: Vec::new(),
            removed: Vec::new(),
            keeps_backup,
            provider_review_required: false,
            keeps_own_status_line: false,
        };
        match self {
            Self::Hooks(plan) => {
                view.added = names(&plan.changes().added);
                view.updated = names(&plan.changes().updated);
                view.removed = names(&plan.changes().removed);
                // Codex trusts a hook by its content, so taking one away needs no new review.
                view.provider_review_required =
                    provider == Provider::Codex && kind == SetupKind::RepairHooks;
            }
            Self::StatusLine(plan) => view.keeps_own_status_line = plan.keeps_own_status_line(),
            Self::LimitsPlugin(_) => {}
        }
        view
    }

    fn apply(self, user_approved: bool) -> Result<(), HookError> {
        match self {
            Self::Hooks(plan) => plan.apply(user_approved).map(drop),
            Self::StatusLine(plan) => plan.apply(user_approved).map(drop),
            Self::LimitsPlugin(plan) => plan.apply(user_approved),
        }
    }
}

struct Pending {
    id: u32,
    configuration: Configuration,
    kind: SetupKind,
    plan: Plan,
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
        let hooks = |action| {
            let overlapping = configuration.overlapping(discovered);
            HookPlan::prepare(&configuration, action, forwarder, &overlapping).map(Plan::Hooks)
        };
        let status_line = |action| {
            StatusLinePlan::prepare(&configuration, action, forwarder).map(Plan::StatusLine)
        };
        let limits_plugin = |action| {
            LimitsPluginPlan::prepare(&configuration, action, forwarder).map(Plan::LimitsPlugin)
        };
        let plan = match kind {
            SetupKind::RepairHooks => hooks(Action::Repair)?,
            SetupKind::RemoveHooks => hooks(Action::Uninstall)?,
            SetupKind::InstallStatusLine => status_line(StatusLineAction::Install)?,
            SetupKind::RemoveStatusLine => status_line(StatusLineAction::Uninstall)?,
            SetupKind::InstallLimitsPlugin => limits_plugin(LimitsPluginAction::Install)?,
            SetupKind::RemoveLimitsPlugin => limits_plugin(LimitsPluginAction::Uninstall)?,
        };
        if !plan.changes_file() {
            return Err(problem(SetupProblem::NothingToChange));
        }
        self.last_id = self.last_id.wrapping_add(1);
        let view = plan.view(self.last_id, kind, configuration.provider);
        self.pending = Some(Pending {
            id: self.last_id,
            configuration,
            kind,
            plan,
            prepared: Instant::now(),
        });
        Ok(view)
    }

    /// Applies the plan with this id and returns what it changed. The plan is used up either
    /// way: after a failure the user is shown a new one.
    pub fn apply(&mut self, id: u32) -> Result<(Configuration, SetupKind), AppError> {
        let pending = self
            .pending
            .take_if(|pending| pending.id == id)
            .filter(|pending| pending.prepared.elapsed() < PLAN_VALIDITY)
            .ok_or(problem(SetupProblem::Expired))?;
        // Sent only by the confirm button of the dialog that showed this plan.
        let user_approved = true;
        pending.plan.apply(user_approved)?;
        Ok((pending.configuration, pending.kind))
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
        plan_of(setup, f, SetupKind::RepairHooks)
    }

    fn plan_of(setup: &mut Setup, f: &Fixture, kind: SetupKind) -> Result<SetupPlanView, AppError> {
        setup.plan_with(
            f.configuration.clone(),
            kind,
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

        assert_eq!(
            setup.apply(view.plan_id),
            Ok((f.configuration.clone(), SetupKind::RepairHooks))
        );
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
    fn removing_the_hooks_leaves_everything_that_is_not_klauvies() {
        for (provider, folder) in [
            (Provider::Claude, "Özel klasör 'x' & y"),
            (Provider::Codex, "Çalışma Alanı"),
        ] {
            let f = fixture(provider, folder);
            let path = f.configuration.hooks_path();
            let original = serde_json::json!({
                "model": "opus",
                "permissions": {"allow": ["Bash(git status)"], "deny": ["Read(.env)"]},
                "enabledPlugins": {"one@market": true},
                "mcpServers": {"docs": {"command": "docs-server"}},
                "hooks": {
                    "Stop": [{"hooks": [{"type": "command", "command": "mine"}]}],
                    "Unknown": [{"matcher": "x", "hooks": []}]
                }
            });
            fs::write(&path, original.to_string()).unwrap();
            let read = || -> serde_json::Value {
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap()
            };
            let mut setup = Setup::default();
            assert_eq!(
                plan_of(&mut setup, &f, SetupKind::RemoveHooks),
                Err(problem(SetupProblem::NothingToChange))
            );
            let view = plan(&mut setup, &f).unwrap();
            let added = view.added;
            setup.apply(view.plan_id).unwrap();
            assert_ne!(read(), original);

            // The hook program may already be gone when the user disconnects.
            fs::remove_file(&f.forwarder).unwrap();
            let view = plan_of(&mut setup, &f, SetupKind::RemoveHooks).unwrap();
            assert_eq!(view.removed, added);
            assert!(view.added.is_empty() && view.updated.is_empty() && view.keeps_backup);
            assert!(!view.provider_review_required);
            assert_eq!(
                setup.apply(view.plan_id),
                Ok((f.configuration.clone(), SetupKind::RemoveHooks))
            );
            assert_eq!(read(), original);
        }
    }

    #[test]
    fn a_hand_edited_klauvie_hook_is_neither_replaced_nor_removed() {
        let f = fixture(Provider::Claude, ".claude");
        let path = f.configuration.hooks_path();
        let mut setup = Setup::default();
        let view = plan(&mut setup, &f).unwrap();
        setup.apply(view.plan_id).unwrap();
        let mut edited: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        edited["hooks"]["Stop"][0]["hooks"][0]["command"] = "something-else.exe".into();
        fs::write(&path, edited.to_string()).unwrap();
        for kind in [SetupKind::RepairHooks, SetupKind::RemoveHooks] {
            assert_eq!(
                plan_of(&mut setup, &f, kind),
                Err(problem(SetupProblem::Conflict))
            );
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), edited.to_string());
    }

    /// Providers are set up one after the other: a failure of one leaves the other as it is.
    #[test]
    fn a_failure_of_one_provider_does_not_undo_the_other() {
        let claude = fixture(Provider::Claude, ".claude");
        let codex = fixture(Provider::Codex, ".codex");
        let mut setup = Setup::default();
        let view = plan(&mut setup, &claude).unwrap();
        setup.apply(view.plan_id).unwrap();
        let installed = fs::read(claude.configuration.hooks_path()).unwrap();

        fs::write(codex.configuration.hooks_path(), b"{ not json").unwrap();
        assert_eq!(
            plan(&mut setup, &codex),
            Err(problem(SetupProblem::InvalidSettings))
        );
        assert_eq!(
            fs::read(claude.configuration.hooks_path()).unwrap(),
            installed
        );
        fs::write(codex.configuration.hooks_path(), b"{}").unwrap();
        let view = plan(&mut setup, &codex).unwrap();
        setup.apply(view.plan_id).unwrap();
    }

    /// An installer that puts Klauvie somewhere else needs one repair and leaves no duplicate.
    #[test]
    fn a_moved_klauvie_points_its_hooks_at_the_new_place() {
        let mut f = fixture(Provider::Claude, ".claude");
        let mut setup = Setup::default();
        let view = plan(&mut setup, &f).unwrap();
        let events = view.added.clone();
        setup.apply(view.plan_id).unwrap();

        let moved = f.forwarder.parent().unwrap().join("Program Files");
        fs::create_dir(&moved).unwrap();
        f.forwarder = moved.join("klauvie-hook.exe");
        fs::write(&f.forwarder, b"synthetic forwarder path").unwrap();
        let view = plan(&mut setup, &f).unwrap();
        assert!(view.added.is_empty());
        assert_eq!(view.updated, events);
        setup.apply(view.plan_id).unwrap();
        let written: serde_json::Value =
            serde_json::from_slice(&fs::read(f.configuration.hooks_path()).unwrap()).unwrap();
        for event in &events {
            let groups = written["hooks"][event].as_array().unwrap();
            assert_eq!(groups.len(), 1, "{event}");
            assert!(groups[0].to_string().contains("Program Files"));
        }
    }

    #[test]
    fn the_users_own_status_line_survives_installing_and_removing() {
        let f = fixture(Provider::Claude, ".claude");
        let path = f.configuration.hooks_path();
        let original = serde_json::json!({
            "model": "opus",
            "statusLine": {"type": "command", "command": "mine.sh", "padding": 1}
        });
        fs::write(&path, original.to_string()).unwrap();
        let mut setup = Setup::default();
        assert_eq!(
            plan_of(&mut setup, &f, SetupKind::RemoveStatusLine),
            Err(problem(SetupProblem::NothingToChange))
        );
        let view = plan_of(&mut setup, &f, SetupKind::InstallStatusLine).unwrap();
        assert!(view.keeps_own_status_line && view.keeps_backup);
        assert!(view.added.is_empty() && view.updated.is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), original.to_string());
        setup.apply(view.plan_id).unwrap();
        let read =
            || -> serde_json::Value { serde_json::from_slice(&fs::read(&path).unwrap()).unwrap() };
        assert_ne!(read(), original);

        let view = plan_of(&mut setup, &f, SetupKind::RemoveStatusLine).unwrap();
        assert!(view.keeps_own_status_line);
        setup.apply(view.plan_id).unwrap();
        assert_eq!(read(), original);
    }

    #[test]
    fn the_limits_plugin_is_added_and_removed_by_its_own_plans() {
        let f = fixture(Provider::Claude, ".claude");
        let mut setup = Setup::default();
        assert!(matches!(
            plan_of(&mut setup, &f, SetupKind::RemoveLimitsPlugin),
            Err(AppError::Setup {
                reason: SetupProblem::NothingToChange
            })
        ));
        let view = plan_of(&mut setup, &f, SetupKind::InstallLimitsPlugin).unwrap();
        assert!(view.file.ends_with("klauvie-limits") && !view.keeps_backup);
        let folder = f.configuration.directory.join("skills/klauvie-limits");
        assert!(!folder.exists());
        setup.apply(view.plan_id).unwrap();
        assert!(folder.is_dir());
        let view = plan_of(&mut setup, &f, SetupKind::RemoveLimitsPlugin).unwrap();
        setup.apply(view.plan_id).unwrap();
        assert!(!folder.exists());
    }

    #[test]
    fn codex_has_no_status_line_to_change() {
        let f = fixture(Provider::Codex, ".codex");
        assert!(plan_of(&mut Setup::default(), &f, SetupKind::InstallStatusLine).is_err());
        assert!(!f.configuration.hooks_path().exists());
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
