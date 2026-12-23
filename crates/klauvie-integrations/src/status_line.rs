//! Claude Code's `statusLine` setting, the documented source of plan limits. There is one status
//! line, so an existing one is wrapped instead of replaced: Klauvie's forwarder runs it with the
//! same input and its output stays what the user sees. The original command is part of the new
//! one, so removing Klauvie's entry restores it exactly.

use std::path::{Path, PathBuf};

use klauvie_adapters::{
    configuration_from_argument, decode_previous_command, encode_previous_command,
};
use klauvie_domain::Provider;
use serde_json::{Value, json};

use crate::{
    Change, Configuration, HookError, Scope,
    hooks::{codex_launcher, forwarder_path, is_forwarder, parse_json, safe_command_path},
    storage::{check_directory, read_optional, replace},
};

const KEY: &str = "statusLine";
const MODE: &str = " claude-statusline --configuration ";
const PREVIOUS: &str = " --then ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusLineAction {
    /// Adds Klauvie's entry, or updates one that names an earlier forwarder path.
    Install,
    Uninstall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusLineState {
    /// No status line of Klauvie's. `other` tells whether the user has their own.
    NotInstalled { other: bool },
    /// Klauvie's entry is in place. `wraps` tells whether it runs the user's own as well.
    Installed { wraps: bool },
    /// Klauvie's entry names another forwarder path. Installing again repairs it.
    Outdated,
    /// The entry cannot be recognised or read, so it is left alone.
    Unreadable,
}

/// A read-only proposal, like `HookPlan`: consent belongs to exactly this plan.
pub struct StatusLinePlan {
    path: PathBuf,
    contents: Option<Vec<u8>>,
    replacement: Option<Vec<u8>>,
    wraps: bool,
}

impl StatusLinePlan {
    pub fn prepare(
        configuration: &Configuration,
        action: StatusLineAction,
        forwarder: &Path,
    ) -> Result<Self, HookError> {
        let path = settings(configuration)?;
        check_directory(&configuration.directory)?;
        let contents = read_optional(&path)?;
        let mut document = parse_json(contents.as_deref())?;
        let original = document.clone();
        let entry = Entry::read(&document, configuration)?;
        let root = document.as_object_mut().ok_or(HookError::InvalidSettings)?;
        let wraps = match action {
            StatusLineAction::Install => {
                let previous = match entry {
                    Entry::Absent => None,
                    Entry::Users(command) => {
                        Some(encode_previous_command(&command).ok_or(HookError::ConflictingHook)?)
                    }
                    Entry::Klauvie { previous, .. } => {
                        previous.as_deref().and_then(encode_previous_command)
                    }
                };
                let command = command(configuration, forwarder, previous.as_deref())?;
                // Padding and refresh settings of an existing entry stay as they are.
                match root.get_mut(KEY) {
                    Some(existing) => existing["command"] = command.into(),
                    None => {
                        root.insert(
                            KEY.to_owned(),
                            json!({"type": "command", "command": command}),
                        );
                    }
                }
                previous.is_some()
            }
            StatusLineAction::Uninstall => match entry {
                Entry::Absent | Entry::Users(_) => false,
                Entry::Klauvie {
                    previous: Some(previous),
                    ..
                } => {
                    root[KEY]["command"] = previous.into();
                    true
                }
                Entry::Klauvie { previous: None, .. } => {
                    root.shift_remove(KEY);
                    false
                }
            },
        };
        let replacement = (document != original)
            .then(|| {
                let mut bytes =
                    serde_json::to_vec_pretty(&document).map_err(|_| HookError::InvalidSettings)?;
                bytes.push(b'\n');
                Ok::<_, HookError>(bytes)
            })
            .transpose()?;
        Ok(Self {
            path,
            contents,
            replacement,
            wraps,
        })
    }

    pub fn target(&self) -> &Path {
        &self.path
    }
    pub fn changes_file(&self) -> bool {
        self.replacement.is_some()
    }
    /// The file exists, so applying the plan keeps a backup of it.
    pub fn keeps_backup(&self) -> bool {
        self.contents.is_some()
    }
    /// The user has their own status line, which keeps working (install) or is put back (remove).
    pub fn keeps_own_status_line(&self) -> bool {
        self.wraps
    }

    pub fn apply(self, user_approved: bool) -> Result<Change, HookError> {
        if !user_approved {
            return Err(HookError::ApprovalRequired);
        }
        let Some(bytes) = self.replacement else {
            return Ok(Change::Unchanged);
        };
        let backup = replace(&self.path, self.contents.as_deref(), &bytes, || Ok(()))?;
        Ok(Change::Updated { backup })
    }
}

impl StatusLineState {
    /// Reads the settings file and writes nothing. None when this configuration has no status
    /// line Klauvie could use: Codex has none, and a project's would override the user's own.
    pub fn read(configuration: &Configuration, forwarder: &Path) -> Option<Self> {
        let path = settings(configuration).ok()?;
        let entry = read_optional(&path)
            .and_then(|contents| parse_json(contents.as_deref()))
            .and_then(|document| Entry::read(&document, configuration));
        Some(match entry {
            Ok(Entry::Absent) => Self::NotInstalled { other: false },
            Ok(Entry::Users(_)) => Self::NotInstalled { other: true },
            Ok(Entry::Klauvie { path, previous }) => {
                let current = forwarder
                    .to_str()
                    .is_some_and(|now| portable(now) == portable(&path));
                if current {
                    Self::Installed {
                        wraps: previous.is_some(),
                    }
                } else {
                    Self::Outdated
                }
            }
            Err(_) => Self::Unreadable,
        })
    }
}

fn settings(configuration: &Configuration) -> Result<PathBuf, HookError> {
    if configuration.provider == Provider::Claude && configuration.scope == Scope::User {
        Ok(configuration.hooks_path())
    } else {
        Err(HookError::UnsafePath)
    }
}

enum Entry {
    Absent,
    Users(String),
    Klauvie {
        path: String,
        previous: Option<String>,
    },
}

impl Entry {
    fn read(document: &Value, configuration: &Configuration) -> Result<Self, HookError> {
        let Some(entry) = document.get(KEY).filter(|entry| !entry.is_null()) else {
            return Ok(Self::Absent);
        };
        let command = entry
            .get("command")
            .and_then(Value::as_str)
            .filter(|_| entry["type"] == "command")
            .ok_or(HookError::InvalidSettings)?;
        if !command.to_ascii_lowercase().contains("klauvie-hook") {
            return Ok(Self::Users(command.to_owned()));
        }
        // An entry that names the forwarder but is not exactly Klauvie's was edited by hand.
        Self::klauvie(command, configuration).ok_or(HookError::ConflictingHook)
    }

    fn klauvie(command: &str, configuration: &Configuration) -> Option<Self> {
        let quoted = powershell()
            .and_then(|launcher| command.strip_prefix(&launcher))
            .and_then(|rest| rest.strip_suffix('"'))
            .and_then(|rest| rest.split_once('\''));
        let (path, arguments) = quoted.or_else(|| {
            command
                .find(MODE)
                .map(|at| command.split_at(at))
                .filter(|(path, _)| bare(path))
        })?;
        let (id, previous) = match arguments.strip_prefix(MODE)?.split_once(PREVIOUS) {
            Some((id, argument)) => (id, Some(decode_previous_command(argument)?)),
            None => (arguments.strip_prefix(MODE)?, None),
        };
        (is_forwarder(Path::new(path))
            && configuration_from_argument(id)?.as_str() == configuration.wire_id())
        .then(|| Self::Klauvie {
            path: path.to_owned(),
            previous,
        })
    }
}

/// Claude Code runs the command through Git Bash when it is installed and through PowerShell
/// otherwise, so it must mean the same in both. A path of plain characters with forward slashes
/// does. Any other path goes through PowerShell, which both shells can start.
fn command(
    configuration: &Configuration,
    forwarder: &Path,
    previous: Option<&str>,
) -> Result<String, HookError> {
    let path = portable(forwarder_path(forwarder)?);
    let mut arguments = format!("{MODE}{}", configuration.wire_id());
    if let Some(previous) = previous {
        arguments.push_str(PREVIOUS);
        arguments.push_str(previous);
    }
    if bare(&path) {
        return Ok(format!("{path}{arguments}"));
    }
    // Codex's rules also exclude what a double-quoted string expands.
    if !safe_command_path(&path, Provider::Codex) {
        return Err(HookError::InvalidForwarder);
    }
    let launcher = powershell().ok_or(HookError::InvalidForwarder)?;
    Ok(format!("{launcher}{path}'{arguments}\""))
}

fn portable(path: &str) -> String {
    path.replace('\\', "/")
}

/// Ends right before the forwarder path: `…/powershell.exe … -Command "& '`.
fn powershell() -> Option<String> {
    codex_launcher().map(|launcher| portable(&launcher))
}

/// Needs no quoting in either shell.
fn bare(path: &str) -> bool {
    path.chars()
        .all(|c| c.is_alphanumeric() || matches!(c, ':' | '/' | '.' | '_' | '-'))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    struct Fixture {
        root: tempfile::TempDir,
        configuration: Configuration,
        forwarder: PathBuf,
    }

    fn fixture(folder: &str) -> Fixture {
        let root = tempfile::tempdir().unwrap();
        let settings = root.path().join(".claude");
        fs::create_dir(&settings).unwrap();
        let programs = root.path().join(folder);
        fs::create_dir(&programs).unwrap();
        let forwarder = programs.join("klauvie-hook.exe");
        fs::write(&forwarder, b"synthetic").unwrap();
        Fixture {
            configuration: Configuration::from_directory(Provider::Claude, Scope::User, &settings)
                .unwrap(),
            forwarder,
            root,
        }
    }

    impl Fixture {
        fn plan(&self, action: StatusLineAction) -> Result<StatusLinePlan, HookError> {
            StatusLinePlan::prepare(&self.configuration, action, &self.forwarder)
        }
        fn apply(&self, action: StatusLineAction) {
            let plan = self.plan(action).unwrap();
            assert!(plan.changes_file());
            assert!(matches!(plan.apply(true), Ok(Change::Updated { .. })));
        }
        fn state(&self) -> StatusLineState {
            StatusLineState::read(&self.configuration, &self.forwarder).unwrap()
        }
        fn write(&self, json: &Value) {
            fs::write(
                self.configuration.hooks_path(),
                serde_json::to_vec(json).unwrap(),
            )
            .unwrap();
        }
        fn read(&self) -> Value {
            serde_json::from_slice(&fs::read(self.configuration.hooks_path()).unwrap()).unwrap()
        }
    }

    #[test]
    fn only_a_path_that_means_the_same_in_both_shells_goes_without_powershell() {
        for path in [
            "C:/Users/ada/klauvie-hook.exe",
            "D:/araç/my_tools-2.0/klauvie-hook.exe",
        ] {
            assert!(bare(path), "{path}");
        }
        for path in [
            "C:/with space/klauvie-hook.exe",
            "C:/Users/RUNNER~1/klauvie-hook.exe",
            "C:/a$b/klauvie-hook.exe",
            "C:/a'b/klauvie-hook.exe",
            "C:/a(b)/klauvie-hook.exe",
            r"C:\Users\ada\klauvie-hook.exe",
        ] {
            assert!(!bare(path), "{path}");
        }
    }

    #[test]
    fn a_new_status_line_is_added_and_removed_without_touching_anything_else() {
        for folder in ["araç", "with space"] {
            let f = fixture(folder);
            let original = json!({"model": "opus", "hooks": {"Stop": []}, "theme": "dark"});
            f.write(&original);
            assert_eq!(f.state(), StatusLineState::NotInstalled { other: false });
            assert!(matches!(
                f.plan(StatusLineAction::Install).unwrap().apply(false),
                Err(HookError::ApprovalRequired)
            ));
            assert_eq!(f.read(), original);

            f.apply(StatusLineAction::Install);
            let command = f.read()[KEY]["command"].as_str().unwrap().to_owned();
            assert!(!command.contains('\\'), "Git Bash would drop these");
            // The temporary folder can need quoting by itself: `C:/Users/RUNNER~1/…`.
            let plain = folder == "araç" && bare(&portable(f.root.path().to_str().unwrap()));
            assert_eq!(command.contains("powershell.exe"), !plain);
            assert_eq!(f.state(), StatusLineState::Installed { wraps: false });
            assert!(!f.plan(StatusLineAction::Install).unwrap().changes_file());

            f.apply(StatusLineAction::Uninstall);
            assert_eq!(f.read(), original);
            assert!(!f.plan(StatusLineAction::Uninstall).unwrap().changes_file());
        }
    }

    #[test]
    fn the_users_own_status_line_is_wrapped_and_restored_exactly() {
        for folder in ["plain", "with space"] {
            let f = fixture(folder);
            let original = json!({KEY: {
                "type": "command", "command": "~/.claude/line.sh \"a b\" | cat",
                "padding": 2, "refreshInterval": 10
            }});
            f.write(&original);
            assert_eq!(f.state(), StatusLineState::NotInstalled { other: true });
            assert!(
                f.plan(StatusLineAction::Install)
                    .unwrap()
                    .keeps_own_status_line()
            );
            f.apply(StatusLineAction::Install);
            let written = f.read();
            assert_eq!(written[KEY]["padding"], 2);
            assert_eq!(written[KEY]["refreshInterval"], 10);
            assert_ne!(written[KEY]["command"], original[KEY]["command"]);
            assert_eq!(f.state(), StatusLineState::Installed { wraps: true });
            f.apply(StatusLineAction::Uninstall);
            assert_eq!(f.read(), original);
        }
    }

    #[test]
    fn a_moved_forwarder_is_updated_and_keeps_the_wrapped_command() {
        let mut f = fixture("old");
        f.write(&json!({KEY: {"type": "command", "command": "mine"}}));
        f.apply(StatusLineAction::Install);
        let moved = f.root.path().join("new place");
        fs::create_dir(&moved).unwrap();
        f.forwarder = moved.join("klauvie-hook.exe");
        fs::write(&f.forwarder, b"synthetic").unwrap();
        assert_eq!(f.state(), StatusLineState::Outdated);
        f.apply(StatusLineAction::Install);
        assert_eq!(f.state(), StatusLineState::Installed { wraps: true });
        f.apply(StatusLineAction::Uninstall);
        assert_eq!(f.read()[KEY]["command"], "mine");
    }

    #[test]
    fn hand_edited_foreign_and_unreadable_entries_are_left_alone() {
        let f = fixture("plain");
        f.write(&json!({}));
        f.apply(StatusLineAction::Install);
        let command = f.read()[KEY]["command"].as_str().unwrap().to_owned();
        let other = "0".repeat(64);
        for edited in [
            format!("{command} && echo hi"),
            format!("{command} --then zz"),
            command.replace(&f.configuration.wire_id(), &other),
            format!("echo x; {command}"),
        ] {
            f.write(&json!({KEY: {"type": "command", "command": edited}}));
            assert_eq!(f.state(), StatusLineState::Unreadable, "{edited}");
            for action in [StatusLineAction::Install, StatusLineAction::Uninstall] {
                assert!(matches!(f.plan(action), Err(HookError::ConflictingHook)));
            }
        }
        for odd in [json!("text"), json!({"type": "static", "command": "x"})] {
            f.write(&json!({KEY: odd}));
            assert_eq!(f.state(), StatusLineState::Unreadable);
            assert!(f.plan(StatusLineAction::Install).is_err());
        }
    }

    #[test]
    fn a_file_changed_after_the_question_is_not_overwritten() {
        let f = fixture("plain");
        f.write(&json!({"model": "a"}));
        let plan = f.plan(StatusLineAction::Install).unwrap();
        assert!(plan.keeps_backup());
        f.write(&json!({"model": "b"}));
        assert!(matches!(plan.apply(true), Err(HookError::ConcurrentChange)));
        assert_eq!(f.read(), json!({"model": "b"}));
    }

    #[test]
    fn only_the_users_own_claude_settings_have_one() {
        let f = fixture("plain");
        for (provider, scope) in [
            (Provider::Codex, Scope::User),
            (Provider::Claude, Scope::Project),
        ] {
            let other = Configuration {
                provider,
                scope,
                directory: f.configuration.directory.clone(),
            };
            assert_eq!(StatusLineState::read(&other, &f.forwarder), None);
            assert!(
                StatusLinePlan::prepare(&other, StatusLineAction::Install, &f.forwarder).is_err()
            );
        }
    }
}
