//! What the uninstaller leaves to Klauvie's own code, each only after its own question to the
//! user (`apps/desktop/src-tauri/installer/hooks.nsh`). Both report to it by exit code.
//!
//! The providers' settings are cleaned before the program is deleted, because a hook that starts
//! a missing program would fail on every event. Only entries that start *this* installation are
//! removed; those of another copy of Klauvie, and everybody else's, stay.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

use klauvie_domain::Provider;
use klauvie_integrations::{
    Action, BridgeState, Configuration, Environment, HookError, HookPlan, Scope, StatusLineAction,
    StatusLinePlan, StatusLineState, starts_forwarder,
};
use klauvie_storage::{DeleteConsent, RuntimeLease, Storage, StorageError};

use crate::{environment, show_session, trust};

/// Codes from here on tell the uninstaller that the work ran to its end. Any other code is a
/// program that did not start or broke off.
const FINISHED: i32 = 64;
const PAGE: u32 = 200;
/// `PanelTrustRecord::scope` of a project.
const PROJECT_SCOPE: u8 = 2;

/// What is still there afterwards, for the uninstaller to tell the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Leftovers {
    /// Klauvie's entries could not be taken out of some Claude Code settings.
    claude: bool,
    codex: bool,
    /// Klauvie's own records could not be read, so project folders were not looked at.
    projects: bool,
    /// Klauvie's extension is in a VS Code. It is the user's to remove.
    bridge: bool,
}

impl Leftovers {
    /// The exit code `hooks.nsh` reads: one bit for each field on top of [`FINISHED`].
    fn exit_code(self) -> i32 {
        [self.claude, self.codex, self.projects, self.bridge]
            .into_iter()
            .enumerate()
            .fold(FINISHED, |code, (bit, left)| code | i32::from(left) << bit)
    }

    fn mark(&mut self, provider: Provider) {
        match provider {
            Provider::Claude => self.claude = true,
            Provider::Codex => self.codex = true,
        }
    }
}

/// Deletes the history, settings, approvals and backups, and the folder Klauvie shares with its
/// VS Code extension. Nothing else below the user's profile is touched.
pub fn delete_local_data() -> i32 {
    let deleted = data_directories().is_ok_and(|(data, bridge)| delete_directories(&data, &bridge));
    if deleted { FINISHED } else { FINISHED | 1 }
}

fn delete_directories(data: &Path, bridge: &Path) -> bool {
    let data =
        !data.exists() || Storage::remove_data_directory(data, DeleteConsent::Confirmed).is_ok();
    // Does not follow links. An open VS Code window may still write here, which is reported.
    let bridge = !bridge.exists() || fs::remove_dir_all(bridge).is_ok();
    data && bridge
}

/// Runs in the uninstaller's process of Klauvie's program, without a window or the runtime.
pub fn remove_integrations() -> i32 {
    let mut left = Leftovers::default();
    let storage = match open_storage() {
        Ok(storage) => storage,
        Err(_) => {
            left.projects = true;
            None
        }
    };
    let projects = match storage.as_ref().map(|(_, storage)| projects(storage)) {
        Some(Ok(projects)) => projects,
        Some(Err(_)) => {
            left.projects = true;
            BTreeSet::new()
        }
        None => BTreeSet::new(),
    };
    let (configurations, unreadable) = configurations(&projects);
    for provider in unreadable {
        left.mark(provider);
    }
    let cleaned = disconnect(&configurations, &trust::forwarder(), &mut left);
    if let Some((_, mut storage)) = storage {
        // As in the app: taking the hooks out withdraws their approval. A record that stays
        // approves nothing on its own, so a failure here is no leftover.
        let _ = storage.transaction(|write| {
            for configuration in &cleaned {
                if let Ok(id) = trust::stored_id(&configuration.wire_id()) {
                    write.delete_panel_trust(configuration.provider, &id)?;
                }
            }
            Ok(())
        });
    }
    left.bridge = matches!(
        Environment::detect(&environment::input()).bridge,
        BridgeState::Current | BridgeState::Outdated
    );
    left.exit_code()
}

#[cfg(windows)]
fn data_directories() -> Result<(PathBuf, PathBuf), StorageError> {
    let data = RuntimeLease::default_directory()?;
    let bridge = show_session::bridge_folder().ok_or(StorageError::MissingLocalAppData)?;
    Ok((data, bridge))
}

/// Klauvie has its production data directory only on Windows so far.
#[cfg(not(windows))]
fn data_directories() -> Result<(PathBuf, PathBuf), StorageError> {
    Err(StorageError::MissingLocalAppData)
}

/// `None` when Klauvie never stored anything. An open Klauvie keeps its records to itself.
fn open_storage() -> Result<Option<(RuntimeLease, Storage)>, StorageError> {
    let (directory, _) = data_directories()?;
    if !directory.is_dir() {
        return Ok(None);
    }
    let lease = RuntimeLease::acquire(&directory)?.ok_or(StorageError::Busy)?;
    let storage = Storage::open(&directory)?;
    Ok(Some((lease, storage)))
}

/// Every project folder Klauvie heard of or has an approval for. Untrusted values.
fn projects(storage: &Storage) -> Result<BTreeSet<String>, StorageError> {
    let mut projects: BTreeSet<String> = storage
        .panel_trust()?
        .into_iter()
        .filter(|record| record.scope == PROJECT_SCOPE)
        .filter_map(|record| {
            let root = Path::new(&record.directory).parent()?;
            root.to_str().map(str::to_owned)
        })
        .collect();
    let mut after = None;
    loop {
        let page = storage.last_known_sessions(after, PAGE)?;
        let Some(last) = page.last() else {
            return Ok(projects);
        };
        after = Some(last.id);
        projects.extend(
            page.into_iter()
                .filter_map(|saved| saved.session.metadata.workspace)
                .map(|workspace| workspace.as_str().to_owned()),
        );
    }
}

/// The user's own configurations and those of all projects, each once.
fn configurations(projects: &BTreeSet<String>) -> (Vec<Configuration>, Vec<Provider>) {
    let projects: Vec<&str> = projects.iter().map(String::as_str).collect();
    let mut found = BTreeMap::new();
    let mut unreadable = Vec::new();
    // One discovery looks into a limited number of projects.
    let mut batches: Vec<&[&str]> = projects.chunks(trust::MAX_PROJECTS).collect();
    if batches.is_empty() {
        batches.push(&[]);
    }
    for batch in batches {
        let discovery = trust::discover_configurations(batch.iter().copied());
        unreadable.extend(discovery.unreadable);
        for configuration in discovery.configurations {
            found.insert(configuration.wire_id(), configuration);
        }
    }
    (found.into_values().collect(), unreadable)
}

/// Returns the configurations that lost their hooks.
fn disconnect(
    configurations: &[Configuration],
    forwarder: &Path,
    left: &mut Leftovers,
) -> Vec<Configuration> {
    let mut cleaned = Vec::new();
    for configuration in configurations {
        match clean(configuration, forwarder) {
            Ok(true) => cleaned.push(configuration.clone()),
            Ok(false) => {}
            Err(_) => left.mark(configuration.provider),
        }
    }
    cleaned
}

/// Whether hooks were removed. The status line goes first: hooks that were changed by hand stop
/// the second step, and the user's own status line should be back either way.
fn clean(configuration: &Configuration, forwarder: &Path) -> Result<bool, HookError> {
    if !starts_forwarder(configuration, forwarder)? {
        return Ok(false);
    }
    // The user agreed in the uninstaller, which started this program for nothing else.
    let user_approved = true;
    if configuration.provider == Provider::Claude
        && configuration.scope == Scope::User
        && matches!(
            StatusLineState::read(configuration, forwarder),
            Some(StatusLineState::Installed { .. })
        )
    {
        StatusLinePlan::prepare(configuration, StatusLineAction::Uninstall, forwarder)?
            .apply(user_approved)?;
    }
    if !starts_forwarder(configuration, forwarder)? {
        return Ok(false);
    }
    HookPlan::prepare(configuration, Action::Uninstall, forwarder, &[])?.apply(user_approved)?;
    // Whatever still starts the program was changed by hand, so it is the user's to remove.
    if starts_forwarder(configuration, forwarder)? {
        return Err(HookError::ConflictingHook);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use klauvie_domain::{
        AgentState, Session, SessionId, SessionKey, SessionLifecycle, SessionMetadata, WorkspaceId,
    };
    use klauvie_storage::PanelTrustRecord;
    use serde_json::{Value, json};

    use super::*;

    const USERS_HOOK: &str = "their-own-hook.cmd";

    struct Computer {
        root: tempfile::TempDir,
    }

    impl Computer {
        fn new() -> Self {
            Self {
                root: tempfile::tempdir().unwrap(),
            }
        }

        /// One copy of Klauvie, in a folder of its own.
        fn copy(&self, folder: &str) -> PathBuf {
            let program = self.root.path().join(folder).join("klauvie-hook.exe");
            fs::create_dir(program.parent().unwrap()).unwrap();
            fs::write(&program, "synthetic").unwrap();
            program
        }

        /// A provider folder with a hook and a status line of the user's own.
        fn provider(&self, provider: Provider, folder: &str) -> Configuration {
            let directory = self.root.path().join(folder);
            fs::create_dir(&directory).unwrap();
            let configuration =
                Configuration::from_directory(provider, Scope::User, &directory).unwrap();
            let mut settings = json!({"hooks": {"Stop": [
                {"hooks": [{"type": "command", "command": USERS_HOOK}]}
            ]}});
            if provider == Provider::Claude {
                settings["statusLine"] = json!({"type": "command", "command": "mine.sh"});
            }
            write(&configuration, &settings);
            configuration
        }
    }

    fn write(configuration: &Configuration, settings: &Value) {
        fs::write(configuration.hooks_path(), settings.to_string()).unwrap();
    }

    fn read(configuration: &Configuration) -> Value {
        serde_json::from_slice(&fs::read(configuration.hooks_path()).unwrap()).unwrap()
    }

    fn connect(configuration: &Configuration, forwarder: &Path) {
        HookPlan::prepare(configuration, Action::Install, forwarder, &[])
            .unwrap()
            .apply(true)
            .unwrap();
        if configuration.provider == Provider::Claude {
            StatusLinePlan::prepare(configuration, StatusLineAction::Install, forwarder)
                .unwrap()
                .apply(true)
                .unwrap();
        }
    }

    #[test]
    fn only_what_starts_this_installation_is_removed() {
        let computer = Computer::new();
        let mine = computer.copy("Türkçe klasör");
        let other = computer.copy("dev");
        let claude = computer.provider(Provider::Claude, ".claude");
        let codex = computer.provider(Provider::Codex, ".codex");
        let elsewhere = computer.provider(Provider::Claude, ".claude-dev");
        let before = [read(&claude), read(&codex)];
        connect(&claude, &mine);
        connect(&codex, &mine);
        connect(&elsewhere, &other);
        let kept = read(&elsewhere);
        assert_ne!([read(&claude), read(&codex)], before);

        let mut left = Leftovers::default();
        let all = [claude.clone(), codex.clone(), elsewhere.clone()];
        let cleaned = disconnect(&all, &mine, &mut left);

        assert_eq!(left, Leftovers::default());
        assert_eq!(cleaned, [claude.clone(), codex.clone()]);
        assert_eq!([read(&claude), read(&codex)], before);
        assert_eq!(read(&elsewhere), kept);
        assert!(disconnect(&all, &mine, &mut left).is_empty());
    }

    #[test]
    fn a_hook_changed_by_hand_stays_and_is_reported() {
        let computer = Computer::new();
        let mine = computer.copy("Klauvie");
        let claude = computer.provider(Provider::Claude, ".claude");
        connect(&claude, &mine);
        let mut settings = read(&claude);
        let ours = &mut settings["hooks"]["Stop"][1]["hooks"][0];
        assert_eq!(ours["type"], "command");
        ours["timeout"] = 1.into();
        write(&claude, &settings);

        let mut left = Leftovers::default();
        assert!(disconnect(std::slice::from_ref(&claude), &mine, &mut left).is_empty());
        assert!(left.claude && !left.codex);
        // The user's own status line is back all the same.
        assert_eq!(read(&claude)["statusLine"]["command"], "mine.sh");
        assert_eq!(read(&claude)["hooks"], settings["hooks"]);
    }

    #[test]
    fn broken_settings_matter_only_when_they_name_klauvie() {
        let computer = Computer::new();
        let mine = computer.copy("Klauvie");
        let claude = computer.provider(Provider::Claude, ".claude");
        for (settings, reported) in [("{ not json", false), ("{ klauvie-hook.exe", true)] {
            fs::write(claude.hooks_path(), settings).unwrap();
            let mut left = Leftovers::default();
            disconnect(std::slice::from_ref(&claude), &mine, &mut left);
            assert_eq!(left.claude, reported, "{settings}");
            assert_eq!(fs::read_to_string(claude.hooks_path()).unwrap(), settings);
        }
    }

    #[test]
    fn projects_come_from_sessions_and_approvals() {
        let data = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(data.path().join("data")).unwrap();
        let seen = PAGE as usize + 1;
        storage
            .transaction(|write| {
                for number in 0..seen {
                    write.save_session(&Session {
                        key: SessionKey {
                            provider: Provider::Claude,
                            session_id: SessionId::new(&format!("synthetic-{number}")).unwrap(),
                        },
                        metadata: SessionMetadata {
                            configuration: None,
                            workspace: Some(
                                WorkspaceId::new(&format!("C:/work/{number}")).unwrap(),
                            ),
                        },
                        lifecycle: SessionLifecycle::Observed,
                        state: AgentState::ReadyToReview,
                        last_activity: None,
                        last_seen_at: SystemTime::now(),
                        state_changed_at: None,
                        agents: Vec::new(),
                    })?;
                }
                write.upsert_panel_trust(&PanelTrustRecord {
                    provider: Provider::Claude,
                    configuration: trust::stored_id(&"a".repeat(64)).unwrap(),
                    scope: PROJECT_SCOPE,
                    surface: 1,
                    capabilities: 1,
                    contract_version: 1,
                    approved_at: SystemTime::now(),
                    directory: "C:/approved/.claude".into(),
                })
            })
            .unwrap();
        let projects = projects(&storage).unwrap();
        assert_eq!(projects.len(), seen + 1);
        assert!(projects.contains("C:/approved") && projects.contains("C:/work/0"));
    }

    #[test]
    fn deleting_local_data_takes_only_klauvies_own_folders() {
        let root = tempfile::tempdir().unwrap();
        let [data, bridge, other] = ["data", "bridge", "other"].map(|name| root.path().join(name));
        fs::create_dir_all(bridge.join("windows")).unwrap();
        fs::write(bridge.join("windows/1.json"), "{}").unwrap();
        fs::create_dir(&other).unwrap();
        let open = Storage::open(&data).unwrap();
        // An open Klauvie keeps its data.
        assert!(!delete_directories(&data, &bridge));
        assert!(data.join("klauvie.db").is_file());
        drop(open);

        // So does a file that is not Klauvie's.
        fs::write(data.join("note.txt"), "mine").unwrap();
        assert!(!delete_directories(&data, &bridge));
        assert_eq!(fs::read_to_string(data.join("note.txt")).unwrap(), "mine");
        assert!(!data.join("klauvie.db").exists());

        fs::remove_file(data.join("note.txt")).unwrap();
        assert!(delete_directories(&data, &bridge));
        assert!(!data.exists() && !bridge.exists() && other.is_dir());
        assert!(delete_directories(&data, &bridge));
    }

    #[test]
    fn the_exit_code_tells_every_leftover_apart() {
        let code = |claude, codex, projects, bridge| {
            Leftovers {
                claude,
                codex,
                projects,
                bridge,
            }
            .exit_code()
        };
        assert_eq!(code(false, false, false, false), 64);
        assert_eq!(code(true, false, false, false), 65);
        assert_eq!(code(false, true, false, false), 66);
        assert_eq!(code(false, false, true, false), 68);
        assert_eq!(code(false, false, false, true), 72);
    }
}
