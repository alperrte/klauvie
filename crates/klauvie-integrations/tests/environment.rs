//! Every computer here is a temporary folder. The user's own is never looked at.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use klauvie_domain::Provider::{Claude, Codex};
use klauvie_integrations::{
    Action, BridgeState, BridgeTarget, Configuration, DiscoveryInput, Editor, Environment,
    EnvironmentInput, HookPlan, HookState, Presence::*, Scope, discover,
};
use tempfile::TempDir;

const CLAUDE_EXTENSION: &str = "anthropic.claude-code-2.1.357-win32-x64";
const CODEX_EXTENSION: &str = "openai.chatgpt-26.1218.51550-win32-x64";
const BRIDGE: &str = "klauvie.klauvie-bridge-0.1.0";
const NOTHING: Environment = Environment {
    claude_code: NotFound,
    claude_code_extension: NotFound,
    codex: NotFound,
    codex_extension: NotFound,
    vs_code: NotFound,
    bridge: BridgeState::Missing,
};

/// A computer whose paths have spaces and Turkish letters.
struct Computer {
    _root: TempDir,
    folder: PathBuf,
}

impl Computer {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Işıl Çağrı Öğüş");
        fs::create_dir(&folder).unwrap();
        Self {
            _root: root,
            folder,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.folder.join(path)
    }

    fn file(&self, path: &str) -> PathBuf {
        let path = self.at(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "synthetic").unwrap();
        path
    }

    fn extension(&self, name: &str) {
        self.file(&format!("home/.vscode/extensions/{name}/package.json"));
    }

    fn vs_code(&self) {
        self.file("local/Programs/Microsoft VS Code/Code.exe");
    }

    fn input(&self) -> EnvironmentInput {
        EnvironmentInput {
            home: Some(self.at("home")),
            local_app_data: Some(self.at("local")),
            roaming_app_data: Some(self.at("roaming")),
            program_files: vec![self.at("Program Files")],
            path: Vec::new(),
            vscode_extensions: None,
        }
    }

    fn detect(&self) -> Environment {
        Environment::detect(&self.input())
    }

    fn contents(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        fn walk(folder: &Path, found: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, found);
                    found.insert(path, None);
                } else {
                    found.insert(path.clone(), Some(fs::read(path).unwrap()));
                }
            }
        }
        let mut found = BTreeMap::new();
        walk(&self.folder, &mut found);
        found
    }
}

/// Takes the right to read a file or folder away and gives it back at the end.
struct Denied(PathBuf);

impl Denied {
    fn new(path: PathBuf) -> Self {
        #[cfg(windows)]
        icacls(&path, &["/deny", "*S-1-1-0:(R)"]);
        #[cfg(unix)]
        set_mode(&path, 0o000);
        Self(path)
    }
}

impl Drop for Denied {
    fn drop(&mut self) {
        #[cfg(windows)]
        icacls(&self.0, &["/remove:d", "*S-1-1-0"]);
        #[cfg(unix)]
        set_mode(&self.0, 0o700);
    }
}

/// Holds a folder so that nobody else can list it, whatever rights the account has.
#[cfg(windows)]
fn lock_folder(path: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    /// Without this flag Windows opens files only.
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .unwrap()
}

#[cfg(windows)]
fn icacls(path: &Path, arguments: &[&str]) {
    let output = std::process::Command::new("icacls")
        .arg(path)
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_computer_with_nothing_installed_says_so() {
    assert_eq!(Computer::new().detect(), NOTHING);
}

#[test]
fn only_claude_is_found() {
    let computer = Computer::new();
    computer.vs_code();
    computer.file("home/.local/bin/claude.exe");
    computer.extension(CLAUDE_EXTENSION);
    assert_eq!(
        computer.detect(),
        Environment {
            claude_code: Found,
            claude_code_extension: Found,
            vs_code: Found,
            ..NOTHING
        }
    );
}

#[test]
fn only_codex_is_found() {
    let computer = Computer::new();
    computer.vs_code();
    computer.file("local/Programs/OpenAI/Codex/bin/codex.exe");
    computer.extension(CODEX_EXTENSION);
    assert_eq!(
        computer.detect(),
        Environment {
            codex: Found,
            codex_extension: Found,
            vs_code: Found,
            ..NOTHING
        }
    );
}

#[test]
fn both_providers_from_npm_need_no_vs_code() {
    let computer = Computer::new();
    computer.file("roaming/npm/claude.cmd");
    computer.file("roaming/npm/codex.cmd");
    assert_eq!(
        computer.detect(),
        Environment {
            claude_code: Found,
            codex: Found,
            ..NOTHING
        }
    );
}

#[test]
fn programs_on_the_path_are_found_and_never_started() {
    let computer = Computer::new();
    let marker = computer.at("started");
    let tools = computer.at("my tools");
    fs::create_dir(&tools).unwrap();
    for name in ["claude.cmd", "codex.cmd"] {
        fs::write(
            tools.join(name),
            format!("@echo off\r\necho x> \"{}\"\r\n", marker.display()),
        )
        .unwrap();
    }
    let mut input = computer.input();
    input.path = vec![
        computer.at("missing"),
        PathBuf::from("relative"),
        tools.clone(),
        tools,
    ];
    let found = Environment::detect(&input);
    assert_eq!((found.claude_code, found.codex), (Found, Found));
    assert!(!marker.exists());
}

#[test]
fn vs_code_in_a_folder_of_its_own_counts_only_with_its_program() {
    let computer = Computer::new();
    computer.file("tools/editor/bin/code.cmd");
    let mut input = computer.input();
    input.path = vec![computer.at("tools/editor/bin")];
    // Another editor with the same command.
    assert_eq!(Environment::detect(&input).vs_code, NotFound);

    // A portable VS Code keeps its extensions next to the program.
    computer.file("tools/editor/Code.exe");
    computer.file(&format!(
        "tools/editor/data/extensions/{BRIDGE}/package.json"
    ));
    let found = Environment::detect(&input);
    assert_eq!((found.vs_code, found.bridge), (Found, BridgeState::Current));
}

#[test]
fn extensions_without_a_vs_code_leave_it_undetermined() {
    let computer = Computer::new();
    computer.extension(CLAUDE_EXTENSION);
    let found = computer.detect();
    assert_eq!(found.vs_code, Undetermined);
    assert_eq!(found.claude_code_extension, Found);
}

#[test]
fn an_old_bridge_is_outdated_until_the_new_one_is_there() {
    let computer = Computer::new();
    computer.vs_code();
    computer.extension(CLAUDE_EXTENSION);
    assert_eq!(computer.detect().bridge, BridgeState::Missing);
    computer.extension("klauvie.klauvie-bridge-0.0.9");
    assert_eq!(computer.detect().bridge, BridgeState::Outdated);
    computer.extension(BRIDGE);
    assert_eq!(computer.detect().bridge, BridgeState::Current);
}

#[test]
fn several_installations_are_looked_at_together() {
    let computer = Computer::new();
    computer.vs_code();
    computer.file("Program Files/Microsoft VS Code Insiders/Code - Insiders.exe");
    computer.file("home/.local/bin/claude.exe");
    computer.file("roaming/npm/claude.cmd");
    computer.extension(BRIDGE);
    let insiders = "home/.vscode-insiders/extensions";
    computer.file(&format!("{insiders}/{CODEX_EXTENSION}/package.json"));
    assert_eq!(
        computer.detect(),
        Environment {
            claude_code: Found,
            codex_extension: Found,
            vs_code: Found,
            bridge: BridgeState::Current,
            ..NOTHING
        }
    );
    // One editor with an old bridge is worth an update, whatever the other one has.
    computer.file(&format!(
        "{insiders}/klauvie.klauvie-bridge-0.0.1/package.json"
    ));
    assert_eq!(computer.detect().bridge, BridgeState::Outdated);
}

fn targets(computer: &Computer) -> Vec<(Editor, BridgeState)> {
    BridgeTarget::all(&computer.input())
        .iter()
        .map(|target| (target.editor, target.state))
        .collect()
}

#[test]
fn every_installed_vs_code_is_a_target_of_its_own() {
    let computer = Computer::new();
    computer.vs_code();
    // Without its command line nothing can be added to it.
    assert_eq!(targets(&computer), []);

    computer.file("local/Programs/Microsoft VS Code/bin/code.cmd");
    computer.file("Program Files/Microsoft VS Code Insiders/Code - Insiders.exe");
    computer.file("Program Files/Microsoft VS Code Insiders/bin/code-insiders.cmd");
    computer.extension(BRIDGE);
    assert_eq!(
        targets(&computer),
        [
            (Editor::Stable, BridgeState::Current),
            (Editor::Insiders, BridgeState::Missing)
        ]
    );
    // A VS Code without the extension does not take it from the one that has it.
    assert_eq!(computer.detect().bridge, BridgeState::Current);
}

#[test]
fn a_vs_code_that_is_only_on_the_path_is_no_target() {
    let computer = Computer::new();
    computer.file("tools/editor/Code.exe");
    computer.file("tools/editor/bin/code.cmd");
    let mut input = computer.input();
    input.path = vec![computer.at("tools/editor/bin")];
    assert_eq!(Environment::detect(&input).vs_code, Found);
    assert_eq!(BridgeTarget::all(&input), []);
}

#[test]
fn an_old_bridge_of_a_vs_code_that_is_gone_is_nothing_to_update() {
    let computer = Computer::new();
    computer.vs_code();
    computer.file("local/Programs/Microsoft VS Code/bin/code.cmd");
    computer.extension(BRIDGE);
    computer.file("home/.vscode-insiders/extensions/klauvie.klauvie-bridge-0.0.1/package.json");
    assert_eq!(computer.detect().bridge, BridgeState::Current);
}

#[test]
fn extensions_kept_elsewhere_are_found() {
    let computer = Computer::new();
    computer.vs_code();
    computer.file(&format!("başka yer/{CODEX_EXTENSION}/package.json"));
    let mut input = computer.input();
    input.vscode_extensions = Some(computer.at("başka yer"));
    assert_eq!(Environment::detect(&input).codex_extension, Found);
}

#[test]
fn an_uninstalled_extension_is_not_installed_although_its_folder_stays() {
    let computer = Computer::new();
    computer.vs_code();
    computer.extension(CLAUDE_EXTENSION);
    computer.extension(BRIDGE);
    let list = computer.at("home/.vscode/extensions/.obsolete");
    fs::write(
        &list,
        format!(r#"{{"{CLAUDE_EXTENSION}":true,"{BRIDGE}":false}}"#),
    )
    .unwrap();
    let found = computer.detect();
    assert_eq!(found.claude_code_extension, NotFound);
    assert_eq!(found.bridge, BridgeState::Current);

    // VS Code's command line sometimes leaves the list empty after an update.
    fs::write(&list, "").unwrap();
    let found = computer.detect();
    assert_eq!(found.claude_code_extension, Found);
    assert_eq!(found.bridge, BridgeState::Current);

    fs::write(&list, "{ broken").unwrap();
    let found = computer.detect();
    assert_eq!(found.claude_code_extension, Undetermined);
    assert_eq!(found.bridge, BridgeState::Undetermined);
    assert_eq!(found.codex_extension, NotFound);
}

#[test]
fn a_leftover_folder_is_not_an_extension() {
    let computer = Computer::new();
    computer.vs_code();
    computer.file(&format!(
        "home/.vscode/extensions/{CLAUDE_EXTENSION}/leftover.log"
    ));
    assert_eq!(computer.detect().claude_code_extension, NotFound);
}

#[test]
fn a_folder_nobody_may_read_is_never_reported_as_not_installed() {
    let computer = Computer::new();
    computer.vs_code();
    computer.extension(CLAUDE_EXTENSION);
    let extensions = computer.at("home/.vscode/extensions");
    // An account with the right to make backups may list a folder it is denied.
    #[cfg(windows)]
    let _locked = lock_folder(&extensions);
    let _denied = Denied::new(extensions);
    let found = computer.detect();
    assert_eq!(found.claude_code_extension, Undetermined);
    assert_eq!(found.codex_extension, Undetermined);
    assert_eq!(found.bridge, BridgeState::Undetermined);
    assert_eq!(found.vs_code, Found);
}

#[test]
fn unknown_places_leave_the_answers_open() {
    assert_eq!(
        Environment::detect(&EnvironmentInput::default()),
        Environment {
            claude_code: Undetermined,
            claude_code_extension: Undetermined,
            codex: Undetermined,
            codex_extension: Undetermined,
            vs_code: Undetermined,
            bridge: BridgeState::Undetermined,
        }
    );
}

#[test]
fn looking_changes_nothing() {
    let computer = Computer::new();
    computer.vs_code();
    computer.extension(CLAUDE_EXTENSION);
    computer.extension(BRIDGE);
    computer.file("home/.vscode/extensions/.obsolete");
    computer.file("home/.claude/settings.json");
    let before = computer.contents();
    computer.detect();
    assert_eq!(computer.contents(), before);
}

/// A profile folder that is there but closed is not the same as no profile.
#[test]
fn discovery_tells_unreadable_from_missing_folders() {
    let computer = Computer::new();
    fs::create_dir_all(computer.at("home/.claude")).unwrap();
    fs::create_dir_all(computer.at("iş profili")).unwrap();
    computer.file("home/.codex");
    let found = discover(&DiscoveryInput {
        home: Some(computer.at("home")),
        claude_config_dir: Some(computer.at("iş profili")),
        ..Default::default()
    });
    assert_eq!(found.configurations.len(), 2);
    assert!(found.configurations.iter().all(|c| c.provider == Claude));
    assert_eq!(found.unreadable.into_iter().collect::<Vec<_>>(), [Codex]);
}

#[test]
fn a_configuration_without_klauvie_hooks_is_absent_and_not_broken() {
    let computer = Computer::new();
    let forwarder = computer.file("app/klauvie-hook.exe");
    let configuration = |path: &str, scope| {
        fs::create_dir_all(computer.at(path)).unwrap();
        Configuration::from_directory(Claude, scope, &computer.at(path)).unwrap()
    };
    let user = configuration("home/.claude", Scope::User);
    let project = configuration("proje/.claude", Scope::Project);
    let all = [user.clone(), project.clone()];
    let state =
        |config: &Configuration| HookState::read(config, &forwarder, &config.overlapping(&all));
    assert_eq!(state(&user), HookState::Absent);

    // Another program's hook is not Klauvie's.
    let foreign = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"other"}]}]}}"#;
    fs::write(user.hooks_path(), foreign).unwrap();
    assert_eq!(state(&user), HookState::Absent);

    HookPlan::prepare(&user, Action::Install, &forwarder, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let installed = HookState::Installed {
        time_limit_outdated: false,
    };
    assert_eq!(state(&user), installed);
    // The user's hooks cover this project, but they are not its own.
    assert_eq!(state(&project), HookState::Absent);

    // One event of many is missing.
    let written = fs::read_to_string(user.hooks_path()).unwrap();
    let mut partial: serde_json::Value = serde_json::from_str(&written).unwrap();
    partial["hooks"]
        .as_object_mut()
        .unwrap()
        .remove("UserPromptSubmit");
    fs::write(user.hooks_path(), partial.to_string()).unwrap();
    assert_eq!(state(&user), HookState::Broken);

    fs::write(user.hooks_path(), "{ broken").unwrap();
    assert_eq!(state(&user), HookState::Broken);

    fs::write(user.hooks_path(), written).unwrap();
    let _denied = Denied::new(user.hooks_path());
    assert_eq!(state(&user), HookState::Unreadable);
}
