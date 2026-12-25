//! Adds Klauvie's own extension to the VS Codes the user agreed to. Klauvie itself writes no
//! file there: VS Code's own command line installs the package that came with Klauvie.

use std::{path::Path, sync::Arc, time::Duration};

use klauvie_integrations::{BridgePackage, BridgeState, BridgeTarget, Editor, EnvironmentInput};
use serde::Serialize;
use tokio::{sync::Mutex, task::spawn_blocking, time::timeout};

use crate::{AppError, environment, show_session, trust};

/// VS Code normally needs a few seconds for each installation, more on a slow or busy disk.
const LIMIT: Duration = Duration::from_secs(90);

/// Why the extension is not in every VS Code the user agreed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BridgeProblem {
    /// The extension's package is missing next to Klauvie's program.
    PackageMissing,
    /// None of the VS Codes agreed to is where its installer puts it any more.
    NoEditor,
    /// VS Code's command line did not start or reported a failure.
    Refused,
    /// VS Code reported no failure, but the extension is not there.
    Unfinished,
}

/// One installation at a time.
#[derive(Debug, Clone, Default)]
pub struct BridgeSetup(Arc<Mutex<()>>);

impl BridgeSetup {
    /// An installation that outlives the limit is not cancelled and still keeps out a second one.
    pub async fn install(self, editors: Vec<Editor>) -> Result<(), AppError> {
        let turn = self.0.try_lock_owned().map_err(|_| AppError::Busy)?;
        let work = spawn_blocking(move || {
            let _turn = turn;
            let folder = trust::forwarder();
            let folder = folder.parent().unwrap_or(Path::new(""));
            install(&environment::input(), folder, &editors)
        });
        match timeout(LIMIT, work).await {
            Ok(Ok(result)) => result.map_err(|reason| AppError::Bridge { reason }),
            Ok(Err(_)) => Err(AppError::Internal),
            Err(_) => Err(AppError::Timeout),
        }
    }
}

fn install(
    input: &EnvironmentInput,
    program_folder: &Path,
    editors: &[Editor],
) -> Result<(), BridgeProblem> {
    let agreed = || {
        let mut targets = BridgeTarget::all(input);
        targets.retain(|target| editors.contains(&target.editor));
        targets
    };
    let targets = agreed();
    if targets.is_empty() {
        return Err(BridgeProblem::NoEditor);
    }
    let package = BridgePackage::beside(program_folder).ok_or(BridgeProblem::PackageMissing)?;
    // A failure in one VS Code does not keep the extension from the other one.
    let mut refused = false;
    for target in targets.iter().filter(|target| target.wants_bridge()) {
        refused |= package.install(target).is_err();
    }
    if refused {
        return Err(BridgeProblem::Refused);
    }
    // What counts is what is there now, not what VS Code said.
    let there = agreed();
    let complete = !there.is_empty() && there.iter().all(|t| t.state == BridgeState::Current);
    complete.then_some(()).ok_or(BridgeProblem::Unfinished)
}

/// Whether an open VS Code window with the extension answers right now. No answer is no error:
/// VS Code may be closed, or a window may need a reload first.
pub async fn connected() -> Result<bool, AppError> {
    spawn_blocking(|| show_session::bridge().is_ok_and(|bridge| bridge.answers()))
        .await
        .map_err(|_| AppError::Internal)
}

#[cfg(all(test, windows))]
mod tests {
    use std::{fs, path::PathBuf};

    use super::*;

    const EXTENSION: &str = "klauvie.klauvie-bridge-0.2.0";

    /// A computer of its own with a VS Code whose command line does what `script` says.
    struct Computer {
        _root: tempfile::TempDir,
        folder: PathBuf,
    }

    impl Computer {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let folder = root.path().join("Işıl & Çağrı (ev) 100%");
            let computer = Self {
                _root: root,
                folder,
            };
            computer.file("app/klauvie-bridge-0.2.0.vsix", "package");
            computer
        }

        fn file(&self, path: &str, content: &str) {
            let path = self.folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }

        /// Notes every start and then runs `script`, both relative to this computer's folder.
        fn editor(&self, editor: Editor, script: &str) {
            let (folder, program, command) = match editor {
                Editor::Stable => ("Microsoft VS Code", "Code.exe", "code.cmd"),
                Editor::Insiders => (
                    "Microsoft VS Code Insiders",
                    "Code - Insiders.exe",
                    "code-insiders.cmd",
                ),
            };
            let root = format!("local/Programs/{folder}");
            self.file(&format!("{root}/{program}"), "program");
            let script = format!(
                "@echo off\r\ncd /d \"%~dp0..\\..\\..\\..\"\r\necho %1 %~nx2>> started.txt\r\n{script}\r\n"
            );
            self.file(&format!("{root}/bin/{command}"), &script);
        }

        fn input(&self) -> EnvironmentInput {
            EnvironmentInput {
                home: Some(self.folder.join("home")),
                local_app_data: Some(self.folder.join("local")),
                ..Default::default()
            }
        }

        fn install(&self, editors: &[Editor]) -> Result<(), BridgeProblem> {
            install(&self.input(), &self.folder.join("app"), editors)
        }

        fn started(&self) -> Vec<String> {
            fs::read_to_string(self.folder.join("started.txt"))
                .unwrap_or_default()
                .lines()
                .map(|line| line.trim().to_owned())
                .collect()
        }
    }

    fn adds(home: &str) -> String {
        let folder = format!(r"home\{home}\extensions\{EXTENSION}");
        format!("mkdir \"{folder}\"\r\necho {{}}> \"{folder}\\package.json\"\r\nexit /b 0")
    }

    #[test]
    fn the_extension_goes_only_where_the_user_agreed_and_only_once() {
        let computer = Computer::new();
        computer.editor(Editor::Stable, &adds(".vscode"));
        computer.editor(Editor::Insiders, &adds(".vscode-insiders"));
        let once = ["--install-extension klauvie-bridge-0.2.0.vsix"];

        assert_eq!(computer.install(&[Editor::Stable]), Ok(()));
        assert_eq!(computer.started(), once);
        assert!(!computer.folder.join("home/.vscode-insiders").exists());

        // What is up to date is left alone.
        assert_eq!(computer.install(&[Editor::Stable]), Ok(()));
        assert_eq!(computer.started(), once);
    }

    #[test]
    fn an_old_version_is_updated() {
        let computer = Computer::new();
        computer.editor(Editor::Stable, &adds(".vscode"));
        computer.file(
            "home/.vscode/extensions/klauvie.klauvie-bridge-0.0.9/package.json",
            "{}",
        );
        assert_eq!(computer.install(&[Editor::Stable]), Ok(()));
        assert_eq!(computer.started().len(), 1);
    }

    #[test]
    fn success_is_reported_only_when_the_extension_is_there() {
        let computer = Computer::new();
        computer.editor(Editor::Stable, "exit /b 0");
        let install = || computer.install(&[Editor::Stable]);
        assert_eq!(install(), Err(BridgeProblem::Unfinished));
        computer.editor(Editor::Stable, "exit /b 1");
        assert_eq!(install(), Err(BridgeProblem::Refused));
    }

    #[test]
    fn a_failing_vs_code_does_not_hold_up_the_other() {
        let computer = Computer::new();
        computer.editor(Editor::Stable, "exit /b 1");
        computer.editor(Editor::Insiders, &adds(".vscode-insiders"));
        let both = [Editor::Stable, Editor::Insiders];
        assert_eq!(computer.install(&both), Err(BridgeProblem::Refused));
        let added = format!("home/.vscode-insiders/extensions/{EXTENSION}/package.json");
        assert!(computer.folder.join(added).is_file());
    }

    #[test]
    fn without_a_package_or_an_editor_nothing_is_started() {
        let computer = Computer::new();
        assert_eq!(
            computer.install(&[Editor::Stable]),
            Err(BridgeProblem::NoEditor)
        );
        computer.editor(Editor::Stable, &adds(".vscode"));
        assert_eq!(computer.install(&[]), Err(BridgeProblem::NoEditor));
        fs::remove_file(computer.folder.join("app/klauvie-bridge-0.2.0.vsix")).unwrap();
        assert_eq!(
            computer.install(&[Editor::Stable]),
            Err(BridgeProblem::PackageMissing)
        );
        assert!(computer.started().is_empty());
    }

    #[test]
    fn a_second_installation_waits_for_the_first() {
        let setup = BridgeSetup::default();
        let _turn = setup.0.clone().try_lock_owned().unwrap();
        let second = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(setup.install(vec![Editor::Stable]));
        assert_eq!(second, Err(AppError::Busy));
    }
}
