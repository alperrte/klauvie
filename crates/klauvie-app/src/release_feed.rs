//! Reads the list of published versions from GitHub with the `curl.exe` that is part of Windows.
//! Tauri's updater has an HTTP client, but only asks about a version it is given: it cannot say
//! which version a trial copy should go to (docs/UPDATES.md). The address and the headers are
//! fixed: nothing about the user, this computer or this copy is sent.

use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
};

use klauvie_integrations::quiet_command;

use crate::updates::{ReleaseFeed, UpdateProblem};

const RELEASES: &str = "https://api.github.com/repos/alperrte/klauvie/releases?per_page=30";
/// Thirty releases with long notes stay well below this.
const MAX_ANSWER_BYTES: u64 = 4 * 1024 * 1024;
/// curl's own exit code for an answer above `--max-filesize`.
const CURL_TOO_LARGE: i32 = 63;

/// The releases of Klauvie's public repository.
#[derive(Debug, Default)]
pub struct GitHubReleases;

impl ReleaseFeed for GitHubReleases {
    fn read(&self) -> Result<Vec<u8>, UpdateProblem> {
        let program = curl().ok_or(UpdateProblem::Unsupported)?;
        let mut child = request(quiet_command(&program))
            .spawn()
            .map_err(|_| UpdateProblem::Unsupported)?;
        let mut output = Vec::new();
        let read = child
            .stdout
            .take()
            .map(|stdout| stdout.take(MAX_ANSWER_BYTES + 1).read_to_end(&mut output));
        // The pipe is closed by now, so a curl with more to say ends as well; its own time limit
        // ends it in any case.
        let status = child.wait().map_err(|_| UpdateProblem::Unreachable)?;
        if output.len() as u64 > MAX_ANSWER_BYTES {
            return Err(UpdateProblem::UnexpectedAnswer);
        }
        if !matches!(read, Some(Ok(_))) {
            return Err(UpdateProblem::Unreachable);
        }
        answer(status.code(), output)
    }
}

#[cfg(windows)]
fn curl() -> Option<PathBuf> {
    let program = crate::folder::windows_directory().join(r"System32\curl.exe");
    program.is_file().then_some(program)
}

#[cfg(not(windows))]
fn curl() -> Option<PathBuf> {
    None
}

fn request(mut command: Command) -> Command {
    command
        // First, or it does not count: the user's own .curlrc must not change this request.
        .arg("--disable")
        .args(["--silent", "--proto", "=https", "--max-redirs", "0"])
        .args(["--connect-timeout", "8", "--max-time", "20"])
        .args(["--max-filesize", &MAX_ANSWER_BYTES.to_string()])
        .args(["--header", "Accept: application/vnd.github+json"])
        .args(["--header", "X-GitHub-Api-Version: 2022-11-28"])
        // GitHub refuses requests without a name.
        .args(["--user-agent", "Klauvie"])
        // The status follows the answer on a line of its own.
        .args(["--write-out", "\\n%{http_code}"])
        .args(["--url", RELEASES])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// Splits what curl wrote into GitHub's status and answer.
fn answer(exit: Option<i32>, mut output: Vec<u8>) -> Result<Vec<u8>, UpdateProblem> {
    match exit {
        Some(0) => {}
        Some(CURL_TOO_LARGE) => return Err(UpdateProblem::UnexpectedAnswer),
        _ => return Err(UpdateProblem::Unreachable),
    }
    let end = output
        .iter()
        .rposition(|byte| *byte == b'\n')
        .ok_or(UpdateProblem::UnexpectedAnswer)?;
    match &output[end + 1..] {
        b"200" => {
            output.truncate(end);
            Ok(output)
        }
        b"403" | b"429" => Err(UpdateProblem::TooManyRequests),
        [b'5', ..] => Err(UpdateProblem::Unreachable),
        _ => Err(UpdateProblem::UnexpectedAnswer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_complete_answer_with_status_200_counts() {
        let read = |exit, output: &str| answer(exit, output.as_bytes().to_vec());
        assert_eq!(read(Some(0), "[\n]\n200").unwrap(), b"[\n]");
        for status in ["403", "429"] {
            assert_eq!(
                read(Some(0), &format!("{{}}\n{status}")),
                Err(UpdateProblem::TooManyRequests)
            );
        }
        assert_eq!(read(Some(0), "\n503"), Err(UpdateProblem::Unreachable));
        for output in ["[]\n301", "{}\n404", "[]", "200"] {
            assert_eq!(
                read(Some(0), output),
                Err(UpdateProblem::UnexpectedAnswer),
                "{output:?}"
            );
        }
        // Not resolved, timed out, untrusted certificate, stopped.
        for exit in [Some(6), Some(28), Some(60), None] {
            assert_eq!(read(exit, "[]\n200"), Err(UpdateProblem::Unreachable));
        }
        assert_eq!(read(Some(63), ""), Err(UpdateProblem::UnexpectedAnswer));
    }

    #[test]
    fn the_request_is_fixed_and_ignores_the_users_curl_settings() {
        let command = request(Command::new("curl"));
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_str().unwrap())
            .collect();
        assert_eq!(args[0], "--disable");
        assert_eq!(args[args.len() - 2..], ["--url", RELEASES]);
        let follows = |name, value| args.windows(2).any(|pair| pair == [name, value]);
        assert!(follows("--proto", "=https"));
        assert!(follows("--max-redirs", "0"));
        assert!(!args.contains(&"--insecure") && !args.contains(&"--location"));
    }
}
