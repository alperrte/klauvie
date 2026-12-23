//! `claude-statusline`: Claude Code runs this instead of the user's own status line command.
//! The session's plan limits and title go to Klauvie, and the user's own command, when there is
//! one, gets the same input and prints to the same place. Klauvie itself prints nothing.

use std::{
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    thread,
};

use klauvie_adapters::{MAX_HOOK_BYTES, encode_status, parse_status_line};
use klauvie_domain::ConfigurationId;

use crate::HookOutcome;

const _: () = assert!(klauvie_adapters::MAX_STATUS_BYTES <= klauvie_ipc::MAX_MESSAGE_BYTES);

/// The outcome of the report and the exit code Claude Code should see.
pub fn run(configuration: ConfigurationId, previous: Option<String>) -> (HookOutcome, i32) {
    let mut input = Vec::new();
    if io::stdin()
        .lock()
        .take(MAX_HOOK_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .is_err()
    {
        return (HookOutcome::StdinError, 0);
    }
    let own = previous.and_then(|command| start(&command, input.clone()));
    let outcome = report(&input, configuration);
    let code = own.map_or(0, |mut child| {
        child
            .wait()
            .ok()
            .and_then(|status| status.code())
            .unwrap_or(1)
    });
    (outcome, code)
}

fn report(input: &[u8], configuration: ConfigurationId) -> HookOutcome {
    let Ok(mut report) = parse_status_line(input) else {
        return HookOutcome::InvalidInput;
    };
    if report.is_empty() {
        return HookOutcome::NothingToReport;
    }
    report.configuration = Some(configuration);
    match encode_status(&report) {
        Ok(message) => HookOutcome::Delivery(klauvie_ipc::forward(&message)),
        Err(_) => HookOutcome::InvalidObservation,
    }
}

/// Starts the user's command with the input on its stdin and this process's own output. None
/// when its shell is missing; Claude Code then shows an empty line, as it would without it.
fn start(command: &str, input: Vec<u8>) -> Option<Child> {
    let mut child = shell(command)?.stdin(Stdio::piped()).spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    // A command that never reads must not hold up the report. Not reading is its choice, so a
    // closed pipe is no error.
    thread::spawn(move || {
        if stdin.write_all(&input).is_ok() {
            let _ = io::copy(&mut io::stdin().lock(), &mut stdin);
        }
    });
    Some(child)
}

/// The shell Claude Code itself used for this process: Git Bash marks its children, and
/// Claude Code uses PowerShell only when there is no Git Bash.
#[cfg(windows)]
fn shell(command: &str) -> Option<Command> {
    use std::{env, path::PathBuf};

    if env::var_os("MSYSTEM").is_none() {
        let mut shell = Command::new("powershell.exe");
        shell.args(["-NoProfile", "-NonInteractive", "-Command", command]);
        return Some(shell);
    }
    let folder = |name: &str, rest: &str| Some(PathBuf::from(env::var_os(name)?).join(rest));
    let bash = [
        env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from),
        env::var_os("SHELL").map(PathBuf::from),
        folder("EXEPATH", "bash.exe"),
        folder("ProgramFiles", r"Git\bin\bash.exe"),
        folder("LOCALAPPDATA", r"Programs\Git\bin\bash.exe"),
    ]
    .into_iter()
    .flatten()
    .find(|path| {
        let named = path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("bash.exe"));
        named && path.is_absolute() && path.is_file()
    })?;
    // The same single argument Claude Code would give it, so quoting behaves the same too.
    let mut shell = Command::new(bash);
    shell.args(["-c", command]);
    Some(shell)
}

#[cfg(not(windows))]
fn shell(command: &str) -> Option<Command> {
    let mut shell = Command::new("sh");
    shell.args(["-c", command]);
    Some(shell)
}
