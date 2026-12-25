//! What is installed on this computer: the providers, VS Code and Klauvie's own extension for
//! it. Looks at a short list of known places, only when asked. It reads names and one small
//! VS Code list, starts no program, uses no network and changes nothing.
//!
//! A finding is not trust. It says that a file with the expected name is there, not who made it,
//! so nothing found here may be started because of it. The one exception is a [`BridgeTarget`],
//! which only looks where VS Code's own installer puts it. The places are those of Windows.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Component, Path, PathBuf, Prefix},
};

use serde_json::Value;

use crate::{
    claude_usage, codex_server, provider_read::extension_version, storage::read_optional,
    vscode_bridge::Editor,
};

/// The version of `apps/vscode-bridge` this version of Klauvie works with.
pub(crate) const BRIDGE_VERSION: [u32; 3] = [0, 2, 0];
const BRIDGE_EXTENSION: &str = "klauvie.klauvie-bridge-";
/// VS Code's list of extension folders that are uninstalled but not deleted yet.
const UNINSTALLED: &str = ".obsolete";
/// Windows cuts the variable off far below this. It only bounds a broken one.
const MAX_PATH_ENTRIES: usize = 512;

const CLAUDE_FILES: [&str; 2] = ["claude.exe", "claude.cmd"];
const CODEX_FILES: [&str; 2] = ["codex.exe", "codex.cmd"];

struct VsCode {
    editor: Editor,
    folder: &'static str,
    program: &'static str,
    command: &'static str,
    /// Where it keeps its extensions below the user's home.
    home: &'static str,
}

const VS_CODES: [VsCode; 2] = [
    VsCode {
        editor: Editor::Stable,
        folder: "Microsoft VS Code",
        program: "Code.exe",
        command: "code.cmd",
        home: ".vscode",
    },
    VsCode {
        editor: Editor::Insiders,
        folder: "Microsoft VS Code Insiders",
        program: "Code - Insiders.exe",
        command: "code-insiders.cmd",
        home: ".vscode-insiders",
    },
];

/// Where to look. Given from outside, so a test can describe a computer of its own.
#[derive(Debug, Clone, Default)]
pub struct EnvironmentInput {
    pub home: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub roaming_app_data: Option<PathBuf>,
    pub program_files: Vec<PathBuf>,
    /// The folders of `PATH`.
    pub path: Vec<PathBuf>,
    /// `VSCODE_EXTENSIONS`: the user keeps extensions somewhere else.
    pub vscode_extensions: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Found,
    NotFound,
    /// A place could not be read, or the traces contradict each other. Never "not installed".
    Undetermined,
}

/// In this order the state of one VS Code outweighs that of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BridgeState {
    Missing,
    Undetermined,
    Current,
    /// At least one VS Code has only an older version.
    Outdated,
}

/// A VS Code of this computer that Klauvie's extension can be added to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeTarget {
    pub editor: Editor,
    pub state: BridgeState,
    /// VS Code's own command line, which adds the extension.
    pub(crate) command: PathBuf,
}

impl BridgeTarget {
    /// Every VS Code in the folder its installer uses, for this user or for the whole computer.
    /// One that is only on `PATH` is left out: whoever changed `PATH` could have put it there.
    pub fn all(input: &EnvironmentInput) -> Vec<Self> {
        VS_CODES
            .iter()
            .filter_map(|vs_code| Self::find(vs_code, input))
            .collect()
    }

    fn find(vs_code: &VsCode, input: &EnvironmentInput) -> Option<Self> {
        let there = |file: &Path| probe(file) == Presence::Found;
        let root = installation_folders(input)
            .map(|base| base.join(vs_code.folder))
            .filter(|root| root.is_absolute() && !on_network(root))
            .find(|root| there(&root.join(vs_code.program)))?;
        let command = root.join("bin").join(vs_code.command);
        let portable = root.join("data");
        let extensions = match &input.vscode_extensions {
            Some(folder) => Some(folder.clone()),
            None if portable.is_dir() => Some(portable.join("extensions")),
            None => input
                .home
                .as_ref()
                .map(|home| home.join(vs_code.home).join("extensions")),
        };
        let state = match extensions {
            Some(folder) => ExtensionFolder::read(folder)
                .map_or(BridgeState::Missing, |folder| BridgeState::within(&folder)),
            None => BridgeState::Undetermined,
        };
        there(&command).then_some(Self {
            editor: vs_code.editor,
            state,
            command,
        })
    }

    /// Whether adding the extension would change anything for the better.
    pub fn wants_bridge(&self) -> bool {
        matches!(self.state, BridgeState::Missing | BridgeState::Outdated)
    }
}

impl BridgeState {
    fn within(folder: &ExtensionFolder) -> Self {
        match folder.newest(BRIDGE_EXTENSION) {
            Ok(Some(version)) if version.as_slice() < BRIDGE_VERSION.as_slice() => Self::Outdated,
            Ok(Some(_)) => Self::Current,
            Ok(None) => Self::Missing,
            Err(Unreadable) => Self::Undetermined,
        }
    }
}

/// Findings about programs only. Whether Klauvie is set up, approved and connected are separate
/// questions with separate answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Environment {
    pub claude_code: Presence,
    pub claude_code_extension: Presence,
    pub codex: Presence,
    pub codex_extension: Presence,
    pub vs_code: Presence,
    pub bridge: BridgeState,
}

impl Environment {
    pub fn detect(input: &EnvironmentInput) -> Self {
        let path = SearchPath::read(&input.path);
        let below = |base: &Option<PathBuf>, folder: &str| base.as_ref().map(|b| b.join(folder));
        let npm = below(&input.roaming_app_data, "npm");
        let (installed, roots) = find_vs_code(input, &path);
        let extensions = ExtensionFolder::all(input, &roots);
        Self {
            claude_code: path.find(
                &CLAUDE_FILES,
                [below(&input.home, ".local/bin"), npm.clone()],
            ),
            claude_code_extension: presence(&extensions, claude_usage::EXTENSION),
            codex: path.find(
                &CODEX_FILES,
                [
                    below(&input.local_app_data, "Programs/OpenAI/Codex/bin"),
                    npm,
                ],
            ),
            codex_extension: presence(&extensions, codex_server::EXTENSION),
            vs_code: match installed {
                // Extensions without a program: removed, or installed where nobody told us.
                Presence::NotFound if !extensions.is_empty() => Presence::Undetermined,
                other => other,
            },
            // A folder left over from a VS Code that is gone is nothing to update.
            bridge: BridgeTarget::all(input)
                .into_iter()
                .map(|target| target.state)
                .max()
                .or_else(|| extensions.iter().map(BridgeState::within).max())
                .unwrap_or(BridgeState::Missing),
        }
    }
}

impl Presence {
    /// One sure finding is enough, but "not found" needs every place to say so.
    fn any(findings: impl IntoIterator<Item = Self>) -> Self {
        findings
            .into_iter()
            .fold(Self::NotFound, |sofar, next| match (sofar, next) {
                (Self::Found, _) | (_, Self::Found) => Self::Found,
                (Self::Undetermined, _) | (_, Self::Undetermined) => Self::Undetermined,
                _ => Self::NotFound,
            })
    }
}

fn probe(file: &Path) -> Presence {
    match fs::metadata(file) {
        Ok(found) if found.is_file() => Presence::Found,
        Ok(_) => Presence::NotFound,
        Err(error) if absent(&error) => Presence::NotFound,
        Err(_) => Presence::Undetermined,
    }
}

fn absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// The folders of `PATH` on this computer. Their files are looked at by name and never started.
struct SearchPath {
    folders: Vec<PathBuf>,
    /// False when a folder was left out, so a missing program proves nothing.
    complete: bool,
}

impl SearchPath {
    fn read(entries: &[PathBuf]) -> Self {
        let mut folders = Vec::new();
        let mut complete = entries.len() <= MAX_PATH_ENTRIES;
        // A relative entry depends on where a program was started and names no place.
        for entry in entries
            .iter()
            .take(MAX_PATH_ENTRIES)
            .filter(|entry| entry.is_absolute())
        {
            if on_network(entry) {
                complete = false;
                continue;
            }
            match entry.canonicalize() {
                // A drive letter or a link can lead to the network as well.
                Ok(folder) if on_network(&folder) => complete = false,
                Ok(folder) if !folders.contains(&folder) => folders.push(folder),
                Ok(_) => {}
                Err(error) if absent(&error) => {}
                Err(_) => complete = false,
            }
        }
        Self { folders, complete }
    }

    /// Looks for any of these names in the usual folders and in `PATH`. A usual folder this
    /// computer does not tell us about leaves the answer open.
    fn find(&self, names: &[&str], usual: impl IntoIterator<Item = Option<PathBuf>>) -> Presence {
        let within = |folder: &PathBuf| Presence::any(names.iter().map(|n| probe(&folder.join(n))));
        Presence::any(
            usual
                .into_iter()
                .map(|folder| folder.as_ref().map_or(Presence::Undetermined, within))
                .chain(self.folders.iter().map(within))
                .chain((!self.complete).then_some(Presence::Undetermined)),
        )
    }
}

fn on_network(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(
            prefix.kind(),
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::DeviceNS(_)
        )
    )
}

/// The folders VS Code's installer chooses from.
fn installation_folders(input: &EnvironmentInput) -> impl Iterator<Item = PathBuf> {
    let programs = input.local_app_data.iter();
    programs
        .map(|folder| folder.join("Programs"))
        .chain(input.program_files.iter().cloned())
}

/// Also returns the folders VS Code was found in, because a portable one keeps its extensions
/// there.
fn find_vs_code(input: &EnvironmentInput, path: &SearchPath) -> (Presence, Vec<PathBuf>) {
    let mut findings = Vec::new();
    let mut roots = Vec::new();
    if input.local_app_data.is_none() || input.program_files.is_empty() || !path.complete {
        findings.push(Presence::Undetermined);
    }
    let bases: Vec<PathBuf> = installation_folders(input).collect();
    for editor in &VS_CODES {
        let usual = bases.iter().map(|base| base.join(editor.folder));
        // Other editors bring a `code.cmd` too, so the program has to be next to it.
        let custom = path
            .folders
            .iter()
            .filter(|folder| probe(&folder.join(editor.command)) == Presence::Found)
            .filter_map(|folder| folder.parent().map(Path::to_path_buf));
        for root in usual.chain(custom) {
            let finding = probe(&root.join(editor.program));
            findings.push(finding);
            if finding == Presence::Found {
                roots.push(root);
            }
        }
    }
    (Presence::any(findings), roots)
}

/// One folder VS Code keeps extensions in. All profiles of an installation share it.
struct ExtensionFolder {
    folder: PathBuf,
    /// Lowercase names. None when the folder could not be read.
    names: Option<Vec<String>>,
    /// Lowercase names of uninstalled extensions. None when VS Code's list is not readable.
    uninstalled: Option<BTreeSet<String>>,
}

impl ExtensionFolder {
    /// Every folder that is there, and one unreadable one when the usual place is unknown.
    fn all(input: &EnvironmentInput, vs_code_roots: &[PathBuf]) -> Vec<Self> {
        let default = [".vscode", ".vscode-insiders"];
        let folders: BTreeSet<PathBuf> = default
            .iter()
            .filter_map(|leaf| Some(input.home.as_ref()?.join(leaf).join("extensions")))
            .chain(input.vscode_extensions.clone())
            .chain(
                vs_code_roots
                    .iter()
                    .map(|root| root.join("data").join("extensions")),
            )
            .collect();
        let unknown_home = input.home.is_none().then(|| Self {
            folder: PathBuf::new(),
            names: None,
            uninstalled: None,
        });
        folders
            .into_iter()
            .filter_map(Self::read)
            .chain(unknown_home)
            .collect()
    }

    fn read(folder: PathBuf) -> Option<Self> {
        let names = match fs::read_dir(&folder) {
            Ok(entries) => entries
                .map(|entry| Ok(entry?.file_name().to_string_lossy().to_lowercase()))
                .collect::<io::Result<Vec<_>>>()
                .ok(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(_) => None,
        };
        Some(Self {
            uninstalled: uninstalled(&folder),
            names,
            folder,
        })
    }

    /// The newest installed version, or an error when that cannot be told.
    fn newest(&self, prefix: &str) -> Result<Option<Vec<u32>>, Unreadable> {
        let names = self.names.as_ref().ok_or(Unreadable)?;
        let mut newest = None;
        let mut unsure = false;
        for name in names {
            let Some(version) = extension_version(name, prefix) else {
                continue;
            };
            match (
                &self.uninstalled,
                // VS Code does not load a folder without this file.
                probe(&self.folder.join(name).join("package.json")),
            ) {
                (_, Presence::NotFound) => {}
                (Some(list), _) if list.contains(name) => {}
                (Some(_), Presence::Found) => newest = newest.max(Some(version)),
                _ => unsure = true,
            }
        }
        if newest.is_none() && unsure {
            return Err(Unreadable);
        }
        Ok(newest)
    }
}

struct Unreadable;

fn uninstalled(folder: &Path) -> Option<BTreeSet<String>> {
    let Some(content) = read_optional(&folder.join(UNINSTALLED)).ok()? else {
        return Some(BTreeSet::new());
    };
    // VS Code itself takes an empty list for one that names nothing.
    if content.is_empty() {
        return Some(BTreeSet::new());
    }
    let list: Value = serde_json::from_slice(&content).ok()?;
    Some(
        list.as_object()?
            .iter()
            .filter(|(_, removed)| removed.as_bool() == Some(true))
            .map(|(name, _)| name.to_lowercase())
            .collect(),
    )
}

fn presence(folders: &[ExtensionFolder], prefix: &str) -> Presence {
    Presence::any(folders.iter().map(|folder| match folder.newest(prefix) {
        Ok(Some(_)) => Presence::Found,
        Ok(None) => Presence::NotFound,
        Err(Unreadable) => Presence::Undetermined,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_expected_bridge_is_the_one_in_this_repository() {
        let manifest =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/vscode-bridge/package.json");
        let manifest: Value = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
        let folder = format!(
            "{}.{}-{}",
            manifest["publisher"].as_str().unwrap(),
            manifest["name"].as_str().unwrap(),
            manifest["version"].as_str().unwrap()
        );
        assert_eq!(
            extension_version(&folder, BRIDGE_EXTENSION),
            Some(BRIDGE_VERSION.to_vec())
        );
    }

    #[test]
    fn network_folders_are_recognised_before_they_are_opened() {
        if cfg!(windows) {
            assert!(on_network(Path::new(r"\\server\share\tools")));
            assert!(on_network(Path::new(r"\\?\UNC\server\share\tools")));
            assert!(!on_network(Path::new(r"\\?\C:\tools")));
            assert!(!on_network(Path::new(r"C:\tools")));
        }
    }
}
