//! "Go to session": brings the VS Code window of a conversation to the front and lets it show
//! exactly that conversation. The UI sends only the session. Every path used here comes from a
//! hook or a window record and is untrusted, so it is validated before it reaches a program.

use std::{
    fmt, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};

use klauvie_domain::{Provider, SessionKey};
use klauvie_integrations::{
    Editor, EditorWindow, ShowError, VsCodeBridge, find_codex_program, read_codex_thread,
};
use serde::Serialize;

use crate::{
    error::AppError,
    folder::{local_directory, local_file},
    trust,
};

/// Why a session was not shown. Carries no path, and nothing was opened on a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SessionProblem {
    /// No open VS Code window has Klauvie's extension.
    NoBridge,
    /// The session's project is open in no VS Code window.
    NoWindow,
    /// It runs in a terminal or in a window Klauvie cannot reach.
    Elsewhere,
    /// Several windows could be meant.
    Ambiguous,
    /// It could not be established which window is the right one.
    NoAnswer,
    /// The provider no longer has the conversation.
    NotFound,
    /// The right window did not come to the front.
    NotFocused,
    /// VS Code did not take the request.
    NotOpened,
    /// This platform or this kind of session has no such window.
    Unsupported,
}

impl From<ShowError> for SessionProblem {
    fn from(error: ShowError) -> Self {
        match error {
            ShowError::NoBridge => Self::NoBridge,
            ShowError::NoWindow => Self::NoWindow,
            ShowError::Elsewhere => Self::Elsewhere,
            ShowError::Ambiguous => Self::Ambiguous,
            ShowError::NoAnswer => Self::NoAnswer,
            ShowError::NotFound => Self::NotFound,
            ShowError::NotFocused => Self::NotFocused,
            ShowError::NotOpened => Self::NotOpened,
            ShowError::Unsupported => Self::Unsupported,
        }
    }
}

/// A session the user was shown, with what is needed to find it. Only the service makes one.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionTarget {
    pub(crate) key: SessionKey,
    pub(crate) workspace: Option<String>,
    /// The Codex folder of the user's approved connection.
    pub(crate) codex_home: Option<PathBuf>,
}

impl fmt::Debug for SessionTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionTarget(..)")
    }
}

/// Makes the folder the VS Code extension waits for. Call it after the runtime has started,
/// which makes and seals the folder around it. A failure shows when a session is opened.
pub fn prepare_session_bridge() {
    let _ = bridge();
}

pub(crate) fn bridge() -> io::Result<VsCodeBridge> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or(io::ErrorKind::NotFound)?;
    VsCodeBridge::open(&Path::new(&local).join("Klauvie").join("bridge"))
}

/// Shows sessions, one at a time: two windows coming to the front at once would help nobody.
#[derive(Debug, Default)]
pub struct SessionOpener {
    busy: AtomicBool,
}

struct Turn<'a>(&'a AtomicBool);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl SessionOpener {
    /// Blocks for up to about half a minute, normally one or two seconds. `before_front` runs once
    /// the right window is proven and is about to come forward, never on an earlier failure.
    pub fn show(
        &self,
        target: &SessionTarget,
        before_front: impl FnOnce(),
    ) -> Result<(), AppError> {
        let _turn = self.turn()?;
        show(target, before_front).map_err(|reason| AppError::Session { reason })
    }

    fn turn(&self) -> Result<Turn<'_>, AppError> {
        if self.busy.swap(true, Ordering::AcqRel) {
            return Err(AppError::RateLimited);
        }
        Ok(Turn(&self.busy))
    }
}

fn show(target: &SessionTarget, before_front: impl FnOnce()) -> Result<(), SessionProblem> {
    if !cfg!(windows) {
        return Err(SessionProblem::Unsupported);
    }
    let bridge = bridge().map_err(|_| SessionProblem::NoBridge)?;
    let candidates = bridge.candidates(&target.key, target.workspace.as_deref())?;
    if target.key.provider == Provider::Codex {
        // A window cannot tell which conversations Codex has; Codex itself can.
        codex_has(target)?;
    }
    let window = candidates.ask()?;
    before_front();
    bring_to_front(window.window())?;
    Ok(window.open()?)
}

fn codex_has(target: &SessionTarget) -> Result<(), SessionProblem> {
    let home = target
        .codex_home
        .as_deref()
        .ok_or(SessionProblem::NoAnswer)?;
    let program = trust::user_home()
        .and_then(|home| find_codex_program(&home))
        .ok_or(SessionProblem::NoAnswer)?;
    match read_codex_thread(&program, home, &target.key.session_id) {
        Ok(Some(thread)) if thread.in_editor => Ok(()),
        Ok(Some(_)) => Err(SessionProblem::Elsewhere),
        Ok(None) => Err(SessionProblem::NotFound),
        Err(_) => Err(SessionProblem::NoAnswer),
    }
}

/// VS Code focuses the window that already has a folder or workspace open. Whether it was the
/// right one is checked by that window itself, which opens nothing without the focus.
fn bring_to_front(window: &EditorWindow) -> Result<(), SessionProblem> {
    let place = place(window).ok_or(SessionProblem::NotFocused)?;
    let program = program(window.editor).ok_or(SessionProblem::NotFocused)?;
    let mut command = Command::new(program);
    // Set when Klauvie itself was started from VS Code; they would turn it into plain Node.
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy().to_uppercase();
        if text == "ELECTRON_RUN_AS_NODE" || text.starts_with("VSCODE_") {
            command.env_remove(name);
        }
    }
    command
        .arg(place)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|_| SessionProblem::NotFocused)
}

/// What tells this window apart from the others, as the window wrote it: with a resolved link
/// VS Code would open another window. None when nothing does.
fn place(window: &EditorWindow) -> Option<&str> {
    if let Some(file) = &window.workspace_file {
        return local_file(file, "code-workspace")
            .is_ok()
            .then_some(file.as_str());
    }
    match window.folders.as_slice() {
        [folder] => local_directory(folder).is_ok().then_some(folder.as_str()),
        _ => None,
    }
}

/// The installed editor, for this user or for the whole computer. Never searched in `PATH`.
fn program(editor: Editor) -> Option<PathBuf> {
    let name = match editor {
        Editor::Stable => r"Microsoft VS Code\Code.exe",
        Editor::Insiders => r"Microsoft VS Code Insiders\Code - Insiders.exe",
    };
    [
        ("LOCALAPPDATA", "Programs"),
        ("ProgramFiles", ""),
        ("ProgramFiles(x86)", ""),
    ]
    .into_iter()
    .filter_map(|(variable, folder)| Some(PathBuf::from(std::env::var_os(variable)?).join(folder)))
    .filter(|root| root.is_absolute())
    .map(|root| root.join(name))
    .find(|program| program.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_waits_for_the_first() {
        let opener = SessionOpener::default();
        let turn = opener.turn().unwrap();
        assert_eq!(opener.turn().err(), Some(AppError::RateLimited));
        drop(turn);
        assert!(opener.turn().is_ok());
    }

    #[test]
    fn a_target_never_shows_its_paths() {
        let target = SessionTarget {
            key: SessionKey {
                provider: Provider::Codex,
                session_id: klauvie_domain::SessionId::new("private").unwrap(),
            },
            workspace: Some(r"C:\private".into()),
            codex_home: None,
        };
        assert!(!format!("{target:?}").contains("private"));
    }
}
