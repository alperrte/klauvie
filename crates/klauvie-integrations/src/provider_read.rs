//! What both short provider readings share: find the program the user's VS Code extension brought
//! along, start it for one reading, exchange JSON lines with it and end it again. Klauvie never
//! connects to a process another program started, and none stays behind between readings.

use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use klauvie_adapters::MAX_REPLY_BYTES;
use tokio::sync::oneshot;

/// After its input closes the program ends by itself; past this it is stopped.
const EXIT_BUDGET: Duration = Duration::from_secs(2);
const CANCEL_CHECK: Duration = Duration::from_millis(100);
const EXIT_CHECK: Duration = Duration::from_millis(20);
/// Notifications and replies one reading looks at before it gives up.
pub(crate) const MAX_LINES: usize = 256;

/// Why there is no reading. Nothing was stored or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderReadError {
    /// The program did not start.
    Start,
    /// It ended or answered in a way this version does not understand.
    Protocol,
    Timeout,
    Cancelled,
}

/// Why a finished reading has no limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoLimits {
    /// The account signs in another way, such as with an API key, and has no plan limits.
    NoPlan,
    /// The provider sent no usable limits or did not say whose they are.
    Unavailable,
}

/// A reading in progress on its own thread. Dropping it stops the reading and its process.
pub struct ProviderRead<T> {
    pub(crate) cancelled: Arc<AtomicBool>,
    outcome: oneshot::Receiver<Result<T, ProviderReadError>>,
}

impl<T: Send + 'static> ProviderRead<T> {
    pub(crate) fn spawn(
        read: impl FnOnce(&AtomicBool) -> Result<T, ProviderReadError> + Send + 'static,
    ) -> io::Result<Self> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let (send, outcome) = oneshot::channel();
        let flag = Arc::clone(&cancelled);
        thread::Builder::new()
            .name("klauvie-provider-read".into())
            .spawn(move || {
                // Nobody listening means the reading was dropped.
                let _ = send.send(read(&flag));
            })?;
        Ok(Self { cancelled, outcome })
    }

    /// Cancel-safe: an unfinished wait loses nothing.
    pub async fn finished(&mut self) -> Result<T, ProviderReadError> {
        (&mut self.outcome)
            .await
            .unwrap_or(Err(ProviderReadError::Protocol))
    }
}

impl<T> Drop for ProviderRead<T> {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

/// The newest version of the extension whose folder starts with `prefix` that has `program`.
pub(crate) fn find_program(home: &Path, prefix: &str, program: &str) -> Option<PathBuf> {
    [".vscode", ".vscode-insiders"]
        .into_iter()
        .find_map(|folder| newest(&home.join(folder).join("extensions"), prefix, program))
}

fn newest(extensions: &Path, prefix: &str, program: &str) -> Option<PathBuf> {
    let mut found: Vec<(Vec<u32>, PathBuf)> = fs::read_dir(extensions)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let version = extension_version(entry.file_name().to_str()?, prefix)?;
            let folder = entry.path().canonicalize().ok()?;
            let program = folder.join(program).canonicalize().ok()?;
            // A link that leads out of the extension is not the extension's program.
            (program.starts_with(&folder) && program.is_file()).then_some((version, program))
        })
        .collect();
    found.sort();
    found.pop().map(|(_, program)| program)
}

/// `openai.chatgpt-26.1215.61830-win32-x64` is version 26.1215.61830.
pub(crate) fn extension_version(folder: &str, prefix: &str) -> Option<Vec<u32>> {
    let version = folder.strip_prefix(prefix)?.split('-').next()?;
    let parts: Vec<u32> = version
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    (parts.len() == 3).then_some(parts)
}

/// Starts without a window and behind the user's own work.
pub(crate) fn quiet_command(program: &Path) -> Command {
    let command = Command::new(program);
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        let mut command = command;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        command
    };
    command
}

/// The process Klauvie started. It is gone when this is dropped, on every path.
struct Process {
    child: Child,
    input: Option<ChildStdin>,
}

impl Drop for Process {
    fn drop(&mut self) {
        // The documented end of a connection: the program leaves when its input closes.
        self.input.take();
        let deadline = Instant::now() + EXIT_BUDGET;
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(EXIT_CHECK);
        }
        // Only ever the child this value owns. An error means it has just ended by itself.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One conversation in JSON lines with a process of Klauvie's own.
pub(crate) struct Connection<'a> {
    process: Process,
    lines: mpsc::Receiver<Vec<u8>>,
    seen: usize,
    deadline: Instant,
    cancelled: &'a AtomicBool,
}

impl<'a> Connection<'a> {
    pub fn open(
        mut command: Command,
        budget: Duration,
        cancelled: &'a AtomicBool,
    ) -> Result<Self, ProviderReadError> {
        let deadline = Instant::now() + budget;
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ProviderReadError::Start)?;
        let output = child.stdout.take();
        let process = Process {
            input: child.stdin.take(),
            child,
        };
        Ok(Self {
            lines: lines(output.ok_or(ProviderReadError::Start)?)?,
            process,
            seen: 0,
            deadline,
            cancelled,
        })
    }

    pub fn send(&mut self, line: &str) -> Result<(), ProviderReadError> {
        self.process
            .input
            .as_mut()
            .ok_or(ProviderReadError::Protocol)?
            .write_all(line.as_bytes())
            .map_err(|_| ProviderReadError::Protocol)
    }

    /// The next line `reply` recognises. Anything else the program says is passed over.
    pub fn next<T>(&mut self, reply: impl Fn(&[u8]) -> Option<T>) -> Result<T, ProviderReadError> {
        loop {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(ProviderReadError::Cancelled);
            }
            let left = self.deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ProviderReadError::Timeout);
            }
            let line = match self.lines.recv_timeout(left.min(CANCEL_CHECK)) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(ProviderReadError::Protocol);
                }
            };
            self.seen += 1;
            if self.seen > MAX_LINES {
                return Err(ProviderReadError::Protocol);
            }
            if let Some(reply) = reply(&line) {
                return Ok(reply);
            }
        }
    }
}

/// Lines of the program's output from a thread of their own, because a pipe read has no
/// timeout. The thread ends with the pipe, at an oversized line or when nobody listens.
fn lines(output: impl Read + Send + 'static) -> Result<mpsc::Receiver<Vec<u8>>, ProviderReadError> {
    let (send, receive) = mpsc::sync_channel(4);
    thread::Builder::new()
        .name("klauvie-provider-output".into())
        .spawn(move || {
            let mut output = BufReader::new(output);
            loop {
                let mut line = Vec::new();
                let limit = MAX_REPLY_BYTES as u64 + 1;
                match output.by_ref().take(limit).read_until(b'\n', &mut line) {
                    Ok(1..) if line.len() <= MAX_REPLY_BYTES => {
                        if send.send(line).is_err() {
                            return;
                        }
                    }
                    _ => return,
                }
            }
        })
        .map_err(|_| ProviderReadError::Start)?;
    Ok(receive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_extension_is_found_by_number_and_never_outside_its_folder() {
        const PREFIX: &str = "openai.chatgpt-";
        const PROGRAM: &str = "bin/program.exe";
        let version = |folder| extension_version(folder, PREFIX);
        assert_eq!(
            version("openai.chatgpt-26.1215.61830-win32-x64"),
            Some(vec![26, 1215, 61830])
        );
        assert_eq!(version("openai.codex-audio-26.1215.61830"), None);
        assert_eq!(version("openai.chatgpt-latest"), None);

        let home = tempfile::tempdir().unwrap();
        assert_eq!(find_program(home.path(), PREFIX, PROGRAM), None);
        let extensions = home.path().join(".vscode/extensions");
        for version in ["9.1.1", "26.2.1", "26.10.1"] {
            let program = extensions
                .join(format!("{PREFIX}{version}-win32-x64"))
                .join(PROGRAM);
            fs::create_dir_all(program.parent().unwrap()).unwrap();
            fs::write(program, b"").unwrap();
        }
        // Newer, but without a program for this computer.
        fs::create_dir_all(extensions.join("openai.chatgpt-27.0.0-darwin-arm64")).unwrap();
        let found = find_program(home.path(), PREFIX, PROGRAM).unwrap();
        assert!(found.to_string_lossy().contains("26.10.1"), "{found:?}");
    }
}
