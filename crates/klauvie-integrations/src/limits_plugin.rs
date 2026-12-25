//! A small Claude Code plugin that hands plan limits to Klauvie. Claude Code raises its documented
//! `session.measure` event with the figures of its own last answer, in the terminal and in the VS
//! Code panel alike. The plugin passes them to the forwarder's status line mode, so Klauvie asks
//! Claude for nothing and never sees the sign-in.
//!
//! It is a folder below `~/.claude/skills`, which Claude Code loads without an entry in the user's
//! settings. Removing Klauvie's three files undoes it completely.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use klauvie_domain::Provider;

use crate::{
    Configuration, HookError, Scope,
    hooks::{forwarder_path, is_forwarder},
    storage::{check_directory, read_optional},
};

const SKILLS: &str = "skills";
const NAME: &str = "klauvie-limits";
const FOLDERS: [&str; 2] = ["hooks", ".claude-plugin"];
/// The manifest makes the folder a plugin, so it is written last and removed first.
const FILES: [&str; 3] = [
    "hooks/register.js",
    "hooks/hooks.json",
    ".claude-plugin/plugin.json",
];
const MANIFEST: &str = include_str!("limits_plugin/plugin.json");
const HOOKS: &str = include_str!("limits_plugin/hooks.json");
const MODULE: &str = include_str!("limits_plugin/register.js");
/// The module's first words, which tell Klauvie's own folder from another of the same name.
const MARK: &str = "// Made by Klauvie.";

type Contents = [Option<Vec<u8>>; FILES.len()];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitsPluginAction {
    /// Adds the plugin, or renews one of an earlier version or program path.
    Install,
    Uninstall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitsPluginState {
    NotInstalled,
    Installed,
    /// Klauvie's own plugin with other contents. `elsewhere`: it starts another copy of Klauvie.
    Outdated {
        elsewhere: bool,
    },
    /// Something else has this name or it cannot be read, so it is left alone.
    Unreadable,
}

impl LimitsPluginState {
    /// Writes nothing. None when this configuration cannot have the plugin: Codex has no such
    /// folder, and a project's would be shared with everybody who opens the project.
    pub fn read(configuration: &Configuration, forwarder: &Path) -> Option<Self> {
        let folder = folder(configuration).ok()?;
        Some(
            read(&folder)
                .and_then(|contents| state(&folder, &contents, configuration, forwarder))
                .unwrap_or(Self::Unreadable),
        )
    }
}

/// A read-only proposal, like `HookPlan`: consent belongs to exactly this plan.
pub struct LimitsPluginPlan {
    folder: PathBuf,
    contents: Contents,
    /// None when there is nothing to do.
    change: Option<Contents>,
}

impl LimitsPluginPlan {
    pub fn prepare(
        configuration: &Configuration,
        action: LimitsPluginAction,
        forwarder: &Path,
    ) -> Result<Self, HookError> {
        let folder = folder(configuration)?;
        let contents = read(&folder)?;
        let state = state(&folder, &contents, configuration, forwarder)?;
        let change = match (action, state) {
            (_, LimitsPluginState::Unreadable) => return Err(HookError::ConflictingHook),
            (LimitsPluginAction::Install, LimitsPluginState::Installed)
            | (LimitsPluginAction::Uninstall, LimitsPluginState::NotInstalled) => None,
            (LimitsPluginAction::Install, _) => {
                forwarder_path(forwarder)?;
                Some(plugin(configuration, forwarder)?.map(|text| Some(text.into_bytes())))
            }
            (LimitsPluginAction::Uninstall, _) => Some(Default::default()),
        };
        Ok(Self {
            folder,
            contents,
            change,
        })
    }

    pub fn target(&self) -> &Path {
        &self.folder
    }
    pub fn changes_file(&self) -> bool {
        self.change.is_some()
    }

    pub fn apply(self, user_approved: bool) -> Result<(), HookError> {
        if !user_approved {
            return Err(HookError::ApprovalRequired);
        }
        let Some(change) = self.change else {
            return Ok(());
        };
        if read(&self.folder)? != self.contents {
            return Err(HookError::ConcurrentChange);
        }
        let files = FILES.map(|file| self.folder.join(file));
        if change.iter().all(Option::is_none) {
            return remove(&self.folder, &files);
        }
        for folder in FOLDERS {
            fs::create_dir_all(self.folder.join(folder))?;
        }
        for (path, bytes) in files.iter().zip(change.iter().flatten()) {
            write(path, bytes)?;
        }
        Ok(())
    }
}

fn folder(configuration: &Configuration) -> Result<PathBuf, HookError> {
    if configuration.provider == Provider::Claude && configuration.scope == Scope::User {
        Ok(configuration.directory.join(SKILLS).join(NAME))
    } else {
        Err(HookError::UnsafePath)
    }
}

/// The three files as Claude Code reads them. A JSON string is a JavaScript string too.
fn plugin(
    configuration: &Configuration,
    forwarder: &Path,
) -> Result<[String; FILES.len()], HookError> {
    let module = MODULE
        .replace("__CONFIGURATION__", &literal(&configuration.wire_id())?)
        .replace("__FORWARDER__", &program(forwarder)?);
    Ok([module, HOOKS.to_owned(), MANIFEST.to_owned()])
}

fn program(forwarder: &Path) -> Result<String, HookError> {
    let path = forwarder
        .to_str()
        .filter(|_| is_forwarder(forwarder))
        .ok_or(HookError::InvalidForwarder)?;
    literal(&path.replace('\\', "/"))
}

fn literal(text: &str) -> Result<String, HookError> {
    serde_json::to_string(text).map_err(|_| HookError::InvalidForwarder)
}

/// Refuses a link anywhere below the configuration's own folder.
fn read(folder: &Path) -> Result<Contents, HookError> {
    let skills = folder.parent().ok_or(HookError::UnsafePath)?;
    let folders = FOLDERS.map(|name| folder.join(name));
    for directory in [skills, folder]
        .into_iter()
        .chain(folders.iter().map(|path| &**path))
    {
        match check_directory(directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            checked => checked?,
        }
    }
    let mut contents = Contents::default();
    for (content, file) in contents.iter_mut().zip(FILES) {
        *content = read_optional(&folder.join(file))?;
    }
    Ok(contents)
}

fn state(
    folder: &Path,
    contents: &Contents,
    configuration: &Configuration,
    forwarder: &Path,
) -> Result<LimitsPluginState, HookError> {
    let expected = plugin(configuration, forwarder)?;
    let same = contents
        .iter()
        .zip(&expected)
        .all(|(content, expected)| content.as_deref() == Some(expected.as_bytes()));
    if same {
        return Ok(LimitsPluginState::Installed);
    }
    if contents.iter().all(Option::is_none) {
        return Ok(if holds_nothing(folder)? {
            LimitsPluginState::NotInstalled
        } else {
            LimitsPluginState::Unreadable
        });
    }
    let module = contents[0].as_deref().map(String::from_utf8_lossy);
    Ok(match module {
        Some(module) if module.starts_with(MARK) => LimitsPluginState::Outdated {
            elsewhere: !module.contains(&program(forwarder)?),
        },
        _ => LimitsPluginState::Unreadable,
    })
}

/// No folder, or only the empty ones an interrupted removal leaves.
fn holds_nothing(folder: &Path) -> io::Result<bool> {
    if !folder.exists() {
        return Ok(true);
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let own = FOLDERS.iter().any(|name| entry.file_name() == *name);
        if !own || !entry.file_type()?.is_dir() || fs::read_dir(entry.path())?.next().is_some() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whole files only: a session that starts now reads the old one or the new one.
fn write(path: &Path, bytes: &[u8]) -> Result<(), HookError> {
    let folder = path.parent().ok_or(HookError::UnsafePath)?;
    let mut file = tempfile::Builder::new()
        .prefix(".klauvie-change-")
        .tempfile_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)
        .map_err(|error| HookError::Io(error.error))?;
    Ok(())
}

/// Takes only Klauvie's files. A folder that then still holds something is the user's.
fn remove(folder: &Path, files: &[PathBuf]) -> Result<(), HookError> {
    for path in files.iter().rev() {
        match fs::remove_file(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            removed => removed?,
        }
    }
    let folders = FOLDERS.map(|name| folder.join(name));
    for directory in folders.iter().map(PathBuf::as_path).chain([folder]) {
        // Refused for a folder that is not empty, which is the point.
        let _ = fs::remove_dir(directory);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        root: tempfile::TempDir,
        configuration: Configuration,
        forwarder: PathBuf,
    }

    fn fixture() -> Fixture {
        let root = tempfile::tempdir().unwrap();
        let settings = root.path().join(".claude");
        fs::create_dir(&settings).unwrap();
        let forwarder = program_in(&root, "Kendi 'klasörüm'");
        Fixture {
            configuration: Configuration::from_directory(Provider::Claude, Scope::User, &settings)
                .unwrap(),
            forwarder,
            root,
        }
    }

    fn program_in(root: &tempfile::TempDir, folder: &str) -> PathBuf {
        let folder = root.path().join(folder);
        fs::create_dir(&folder).unwrap();
        let forwarder = folder.join("klauvie-hook.exe");
        fs::write(&forwarder, b"synthetic").unwrap();
        forwarder
    }

    impl Fixture {
        fn plan(&self, action: LimitsPluginAction) -> Result<LimitsPluginPlan, HookError> {
            LimitsPluginPlan::prepare(&self.configuration, action, &self.forwarder)
        }
        fn apply(&self, action: LimitsPluginAction) {
            let plan = self.plan(action).unwrap();
            assert!(plan.changes_file());
            plan.apply(true).unwrap();
        }
        fn state(&self) -> LimitsPluginState {
            LimitsPluginState::read(&self.configuration, &self.forwarder).unwrap()
        }
        fn skills(&self) -> PathBuf {
            self.configuration.directory.join(SKILLS)
        }
        fn module(&self) -> PathBuf {
            self.skills().join(NAME).join(FILES[0])
        }
    }

    #[test]
    fn the_plugin_appears_only_with_consent_and_leaves_without_a_trace() {
        let f = fixture();
        let users = f.skills().join("theirs");
        fs::create_dir_all(&users).unwrap();
        fs::write(users.join("SKILL.md"), "mine").unwrap();
        assert_eq!(f.state(), LimitsPluginState::NotInstalled);
        assert!(
            !f.plan(LimitsPluginAction::Uninstall)
                .unwrap()
                .changes_file()
        );
        assert!(matches!(
            f.plan(LimitsPluginAction::Install).unwrap().apply(false),
            Err(HookError::ApprovalRequired)
        ));
        assert_eq!(f.state(), LimitsPluginState::NotInstalled);

        f.apply(LimitsPluginAction::Install);
        assert_eq!(f.state(), LimitsPluginState::Installed);
        assert!(!f.plan(LimitsPluginAction::Install).unwrap().changes_file());
        let module = fs::read_to_string(f.module()).unwrap();
        assert!(module.contains("Kendi 'klasörüm'/klauvie-hook.exe\""));
        assert!(module.contains(&f.configuration.wire_id()));
        assert!(!module.contains("__"), "a placeholder was left");
        let entries = fs::read_dir(f.module().parent().unwrap()).unwrap().count();
        assert_eq!(entries, 2, "no temporary file stays");
        assert!(!f.configuration.hooks_path().exists(), "settings untouched");

        f.apply(LimitsPluginAction::Uninstall);
        assert_eq!(f.state(), LimitsPluginState::NotInstalled);
        assert!(!f.skills().join(NAME).exists());
        assert_eq!(fs::read_to_string(users.join("SKILL.md")).unwrap(), "mine");
    }

    #[test]
    fn a_moved_program_and_an_older_version_are_renewed() {
        let mut f = fixture();
        f.apply(LimitsPluginAction::Install);
        let old = std::mem::replace(&mut f.forwarder, program_in(&f.root, "moved"));
        assert_eq!(f.state(), LimitsPluginState::Outdated { elsewhere: true });
        f.apply(LimitsPluginAction::Install);
        assert_eq!(f.state(), LimitsPluginState::Installed);
        assert!(
            !fs::read_to_string(f.module())
                .unwrap()
                .contains(&program(&old).unwrap())
        );

        let module = fs::read_to_string(f.module()).unwrap();
        fs::write(f.module(), format!("{module}\n// older")).unwrap();
        assert_eq!(f.state(), LimitsPluginState::Outdated { elsewhere: false });
        f.apply(LimitsPluginAction::Uninstall);
        assert_eq!(f.state(), LimitsPluginState::NotInstalled);
    }

    #[test]
    fn a_folder_of_the_same_name_that_is_not_klauvies_is_left_alone() {
        for file in ["SKILL.md", FILES[0], FILES[2], "hooks/notes.txt"] {
            let f = fixture();
            let path = f.skills().join(NAME).join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "mine").unwrap();
            assert_eq!(f.state(), LimitsPluginState::Unreadable, "{file}");
            for action in [LimitsPluginAction::Install, LimitsPluginAction::Uninstall] {
                assert!(matches!(f.plan(action), Err(HookError::ConflictingHook)));
            }
            assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
        }
    }

    #[test]
    fn an_interrupted_change_can_be_finished_and_foreign_files_survive_removal() {
        let f = fixture();
        f.apply(LimitsPluginAction::Install);
        let folder = f.skills().join(NAME);
        fs::remove_file(folder.join(FILES[2])).unwrap();
        assert_eq!(f.state(), LimitsPluginState::Outdated { elsewhere: false });
        f.apply(LimitsPluginAction::Install);
        fs::write(folder.join("note.txt"), "mine").unwrap();
        assert_eq!(f.state(), LimitsPluginState::Installed);
        f.apply(LimitsPluginAction::Uninstall);
        assert_eq!(fs::read_to_string(folder.join("note.txt")).unwrap(), "mine");

        fs::remove_file(folder.join("note.txt")).unwrap();
        fs::create_dir(folder.join(FOLDERS[0])).unwrap();
        assert_eq!(f.state(), LimitsPluginState::NotInstalled);
        f.apply(LimitsPluginAction::Install);
        assert_eq!(f.state(), LimitsPluginState::Installed);
    }

    #[test]
    fn a_folder_changed_after_the_question_is_not_overwritten() {
        let f = fixture();
        let plan = f.plan(LimitsPluginAction::Install).unwrap();
        fs::create_dir_all(f.module().parent().unwrap()).unwrap();
        fs::write(f.module(), "mine").unwrap();
        assert!(matches!(plan.apply(true), Err(HookError::ConcurrentChange)));
        assert_eq!(fs::read_to_string(f.module()).unwrap(), "mine");
    }

    #[test]
    fn only_the_users_own_claude_folder_can_have_it() {
        let f = fixture();
        for (provider, scope) in [
            (Provider::Codex, Scope::User),
            (Provider::Claude, Scope::Project),
        ] {
            let other = Configuration {
                provider,
                scope,
                directory: f.configuration.directory.clone(),
            };
            assert_eq!(LimitsPluginState::read(&other, &f.forwarder), None);
            assert!(
                LimitsPluginPlan::prepare(&other, LimitsPluginAction::Install, &f.forwarder)
                    .is_err()
            );
        }
    }
}
