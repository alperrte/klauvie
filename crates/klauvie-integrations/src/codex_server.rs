//! One short reading of the signed-in Codex account and of conversation titles. Klauvie starts
//! the Codex program the user already has, asks its App Server the few questions in
//! [`klauvie_adapters::Call`] and closes it again. It never connects to a server another
//! program started, and no process stays behind between readings.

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
    time::{Duration, Instant, SystemTime},
};

use klauvie_adapters::{Call, CodexThread, Incoming, MAX_REPLY_BYTES, Reply, parse_incoming};
use klauvie_domain::{
    Provider, SessionId, SessionKey, SessionTitle, UsageAccount, UsageReport, UsageSource,
    UsageWindow,
};
use tokio::sync::oneshot;

/// Conversations whose title one reading asks for.
pub const MAX_CODEX_TITLES: usize = 8;
/// A reading normally takes about three seconds, most of it Codex asking its own service.
const READ_BUDGET: Duration = Duration::from_secs(20);
/// One conversation is looked up while the user waits.
const THREAD_BUDGET: Duration = Duration::from_secs(8);
/// After its input closes the server ends by itself; past this it is stopped.
const EXIT_BUDGET: Duration = Duration::from_secs(2);
const CANCEL_CHECK: Duration = Duration::from_millis(100);
const EXIT_CHECK: Duration = Duration::from_millis(20);
/// Notifications and replies one reading looks at before it gives up.
const MAX_LINES: usize = 256;

/// Where the VS Code extension keeps its program for this computer.
#[cfg(all(windows, target_arch = "x86_64"))]
const PROGRAM: &str = "bin/windows-x86_64/codex.exe";
#[cfg(all(windows, target_arch = "aarch64"))]
const PROGRAM: &str = "bin/windows-aarch64/codex.exe";
#[cfg(not(windows))]
const PROGRAM: &str = "bin/codex";
const EXTENSION: &str = "openai.chatgpt-";

/// Why there is no reading. Nothing was stored or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexReadError {
    /// The program did not start.
    Start,
    /// It ended or answered in a way this version does not understand.
    Protocol,
    Timeout,
    Cancelled,
}

/// Why a finished reading has no limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoCodexLimits {
    /// The account signs in another way, such as with an API key, and has no plan limits.
    NoPlan,
    /// The provider named no account, sent no usable limits, or did not say whose they are.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexReading {
    pub usage: Result<UsageReport, NoCodexLimits>,
    pub titles: Vec<(SessionKey, SessionTitle)>,
}

/// The newest installed Codex program of the user's VS Code extension.
pub fn find_codex_program(home: &Path) -> Option<PathBuf> {
    [".vscode", ".vscode-insiders"]
        .into_iter()
        .find_map(|folder| newest_program(&home.join(folder).join("extensions")))
}

fn newest_program(extensions: &Path) -> Option<PathBuf> {
    let mut found: Vec<(Vec<u32>, PathBuf)> = fs::read_dir(extensions)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let version = extension_version(entry.file_name().to_str()?)?;
            let folder = entry.path().canonicalize().ok()?;
            let program = folder.join(PROGRAM).canonicalize().ok()?;
            // A link that leads out of the extension is not the extension's program.
            (program.starts_with(&folder) && program.is_file()).then_some((version, program))
        })
        .collect();
    found.sort();
    found.pop().map(|(_, program)| program)
}

/// `openai.chatgpt-26.1215.61830-win32-x64` is version 26.1215.61830.
fn extension_version(folder: &str) -> Option<Vec<u32>> {
    let version = folder.strip_prefix(EXTENSION)?.split('-').next()?;
    let parts: Vec<u32> = version
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    (parts.len() == 3).then_some(parts)
}

/// A reading in progress on its own thread. Dropping it stops the reading and its process.
pub struct CodexRead {
    cancelled: Arc<AtomicBool>,
    outcome: oneshot::Receiver<Result<CodexReading, CodexReadError>>,
}

impl CodexRead {
    /// `home` is the Codex folder of the configuration the user approved, so the reading is
    /// about the account of exactly those sessions.
    pub fn start(program: &Path, home: &Path, sessions: Vec<SessionKey>) -> io::Result<Self> {
        Self::spawn(app_server(program, home), sessions, READ_BUDGET)
    }

    fn spawn(command: Command, sessions: Vec<SessionKey>, budget: Duration) -> io::Result<Self> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let (send, outcome) = oneshot::channel();
        let flag = Arc::clone(&cancelled);
        thread::Builder::new()
            .name("klauvie-codex-read".into())
            .spawn(move || {
                // Nobody listening means the reading was dropped.
                let _ = send.send(read(command, &sessions, budget, &flag));
            })?;
        Ok(Self { cancelled, outcome })
    }

    /// Cancel-safe: an unfinished wait loses nothing.
    pub async fn finished(&mut self) -> Result<CodexReading, CodexReadError> {
        (&mut self.outcome)
            .await
            .unwrap_or(Err(CodexReadError::Protocol))
    }
}

impl Drop for CodexRead {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

fn app_server(program: &Path, home: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .arg("app-server")
        .env("CODEX_HOME", home)
        .current_dir(home);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    command
}

/// The process Klauvie started. It is gone when this is dropped, on every path.
struct Server {
    child: Child,
    input: Option<ChildStdin>,
}

impl Server {
    fn send(&mut self, call: Call<'_>, id: u64) -> Result<(), CodexReadError> {
        self.input
            .as_mut()
            .ok_or(CodexReadError::Protocol)?
            .write_all(call.line(id).as_bytes())
            .map_err(|_| CodexReadError::Protocol)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // The documented end of a connection: the server leaves when its input closes.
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

/// Starts the server and introduces Klauvie, which comes before every question.
fn connect(
    mut command: Command,
    budget: Duration,
    cancelled: &AtomicBool,
) -> Result<(Server, Replies<'_>), CodexReadError> {
    const INITIALIZE: u64 = 1;

    let deadline = Instant::now() + budget;
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| CodexReadError::Start)?;
    let output = child.stdout.take();
    let mut server = Server {
        input: child.stdin.take(),
        child,
    };
    let lines = lines(output.ok_or(CodexReadError::Start)?)?;
    let mut replies = Replies {
        lines,
        seen: 0,
        deadline,
        cancelled,
    };

    server.send(Call::Initialize, INITIALIZE)?;
    loop {
        match replies.next()? {
            (INITIALIZE, Some(_)) => break,
            (INITIALIZE, None) => return Err(CodexReadError::Protocol),
            _ => {}
        }
    }
    server.send(Call::Initialized, 0)?;
    Ok((server, replies))
}

/// What Codex itself knows about one conversation; None when it has no such conversation.
/// Blocks for a second or two and leaves no process behind.
pub fn read_codex_thread(
    program: &Path,
    home: &Path,
    session: &SessionId,
) -> Result<Option<CodexThread>, CodexReadError> {
    thread_of(app_server(program, home), session, THREAD_BUDGET)
}

fn thread_of(
    command: Command,
    session: &SessionId,
    budget: Duration,
) -> Result<Option<CodexThread>, CodexReadError> {
    const THREAD: u64 = 2;
    let cancelled = AtomicBool::new(false);
    let (mut server, mut replies) = connect(command, budget, &cancelled)?;
    server.send(Call::ReadThread(session), THREAD)?;
    loop {
        if let (THREAD, reply) = replies.next()? {
            // An answer about another conversation says nothing about this one.
            return Ok(reply
                .and_then(|reply| reply.thread)
                .filter(|thread| thread.id == *session));
        }
    }
}

fn read(
    command: Command,
    sessions: &[SessionKey],
    budget: Duration,
    cancelled: &AtomicBool,
) -> Result<CodexReading, CodexReadError> {
    const ACCOUNT: u64 = 2;
    const LIMITS: u64 = 3;
    const FIRST_THREAD: u64 = 10;

    let (mut server, mut replies) = connect(command, budget, cancelled)?;
    let sessions: Vec<&SessionKey> = sessions
        .iter()
        .filter(|key| key.provider == Provider::Codex)
        .take(MAX_CODEX_TITLES)
        .collect();
    server.send(Call::ReadAccount, ACCOUNT)?;
    server.send(Call::ReadLimits, LIMITS)?;
    for (id, session) in (FIRST_THREAD..).zip(&sessions) {
        server.send(Call::ReadThread(&session.session_id), id)?;
    }

    let (mut account, mut limits) = (None, None);
    let mut titles = Vec::new();
    let mut waiting = sessions.len();
    while account.is_none() || limits.is_none() || waiting > 0 {
        let (id, reply) = replies.next()?;
        match id {
            ACCOUNT => account = Some(reply),
            LIMITS => limits = Some(reply),
            _ => {
                let asked = id
                    .checked_sub(FIRST_THREAD)
                    .and_then(|index| sessions.get(usize::try_from(index).ok()?));
                let Some(session) = asked else { continue };
                waiting = waiting.saturating_sub(1);
                // An answer about another conversation names nothing.
                if let Some(thread) = reply.and_then(|reply| reply.thread)
                    && thread.id == session.session_id
                    && let Some(title) = thread.title
                {
                    titles.push(((*session).clone(), title));
                }
            }
        }
    }
    let usage = usage(
        account.flatten().unwrap_or_default(),
        limits.flatten().unwrap_or_default(),
        SystemTime::now(),
    );
    Ok(CodexReading { usage, titles })
}

fn usage(account: Reply, limits: Reply, read_at: SystemTime) -> Result<UsageReport, NoCodexLimits> {
    match account.plan_account {
        Some(true) => {}
        Some(false) => return Err(NoCodexLimits::NoPlan),
        // A refused or empty answer is no statement about the plan.
        None => return Err(NoCodexLimits::Unavailable),
    }
    // A workspace can have several members with limits of their own, so both IDs are needed.
    // With one missing the values could land on another account and are not used.
    let (Some(user), Some(workspace)) = (account.user, limits.workspace) else {
        return Err(NoCodexLimits::Unavailable);
    };
    let windows: Vec<UsageWindow> = limits
        .limits
        .into_iter()
        .filter_map(|limit| limit.window(read_at))
        .collect();
    UsageReport::new(
        Provider::Codex,
        account_key(&user, &workspace).ok_or(NoCodexLimits::Unavailable)?,
        UsageSource::Account,
        read_at,
        windows,
    )
    .ok_or(NoCodexLimits::Unavailable)
}

/// A digest, so the provider's own IDs are never stored.
fn account_key(user: &str, workspace: &str) -> Option<UsageAccount> {
    let mut hasher = blake3::Hasher::new_derive_key("klauvie 2026-12 codex usage account");
    for part in [workspace, user] {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    UsageAccount::new(hasher.finalize().to_hex().as_str())
}

struct Replies<'a> {
    lines: mpsc::Receiver<Vec<u8>>,
    seen: usize,
    deadline: Instant,
    cancelled: &'a AtomicBool,
}

impl Replies<'_> {
    /// The next reply to a call of ours. Anything else the server says is passed over.
    fn next(&mut self) -> Result<(u64, Option<Reply>), CodexReadError> {
        loop {
            if self.cancelled.load(Ordering::Acquire) {
                return Err(CodexReadError::Cancelled);
            }
            let left = self.deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(CodexReadError::Timeout);
            }
            let line = match self.lines.recv_timeout(left.min(CANCEL_CHECK)) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(CodexReadError::Protocol),
            };
            self.seen += 1;
            if self.seen > MAX_LINES {
                return Err(CodexReadError::Protocol);
            }
            if let Ok(Incoming::Reply(id, reply)) = parse_incoming(&line) {
                return Ok((id, reply));
            }
        }
    }
}

/// Lines of the server's output from a thread of their own, because a pipe read has no
/// timeout. The thread ends with the pipe, at an oversized line or when nobody listens.
fn lines(output: impl Read + Send + 'static) -> Result<mpsc::Receiver<Vec<u8>>, CodexReadError> {
    let (send, receive) = mpsc::sync_channel(4);
    thread::Builder::new()
        .name("klauvie-codex-output".into())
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
        .map_err(|_| CodexReadError::Start)?;
    Ok(receive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use klauvie_domain::UsagePeriod;

    const SERVER: &str = "KLAUVIE_TEST_APP_SERVER";

    /// Not a test: the other half of the tests below. They start this test program again with
    /// `SERVER` set, and it then plays an App Server on its standard streams.
    #[test]
    fn app_server_stand_in() {
        let Ok(behaviour) = std::env::var(SERVER) else {
            return;
        };
        let say = |line: String| {
            let mut out = io::stdout().lock();
            writeln!(out, "{line}").unwrap();
            out.flush().unwrap();
        };
        for line in io::stdin().lock().lines() {
            let message: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
            let id = &message["id"];
            match (message["method"].as_str().unwrap(), behaviour.as_str()) {
                ("initialize", "silent") => {}
                ("initialize", "stubborn") => loop {
                    thread::sleep(Duration::from_secs(1));
                },
                ("initialize", "quits") => std::process::exit(3),
                ("initialize", "refuses") => say(format!(r#"{{"id":{id},"error":{{}}}}"#)),
                ("initialize", "floods") => (0..MAX_LINES + 5)
                    .for_each(|_| say(r#"{"method":"skills/changed","params":{}}"#.into())),
                ("initialize", _) => {
                    say(r#"{"method":"skills/changed","params":{}}"#.into());
                    say(format!(r#"{{"id":{id},"result":{{"userAgent":"x"}}}}"#));
                }
                ("account/read", "api-key") => say(format!(
                    r#"{{"id":{id},"result":{{"account":{{"type":"apiKey"}}}}}}"#
                )),
                ("account/read", "no-account") => {
                    say(format!(r#"{{"id":{id},"result":{{"account":null}}}}"#));
                }
                ("account/read", "account-refused") => {
                    say(format!(r#"{{"id":{id},"error":{{"code":1}}}}"#));
                }
                ("account/read", _) => say(format!(
                    r#"{{"id":{id},"result":{{"account":{{"type":"chatgpt","email":"a@b.example"}},"userId":"user-1"}}}}"#
                )),
                ("account/rateLimits/read", "api-key") => {
                    say(format!(r#"{{"id":{id},"error":{{"code":1}}}}"#));
                }
                ("account/rateLimits/read", kind) => {
                    let owner = if kind == "unowned" {
                        "null"
                    } else {
                        r#""workspace-1""#
                    };
                    let resets = SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap()
                        .as_secs()
                        + 3600;
                    say(format!(
                        r#"{{"id":{id},"result":{{"accountId":{owner},"rateLimits":{{"limitId":"codex","primary":{{"usedPercent":12,"windowDurationMins":300,"resetsAt":{resets}}},"secondary":{{"usedPercent":36,"windowDurationMins":10080,"resetsAt":1}}}}}}}}"#
                    ));
                }
                ("thread/read", _) => {
                    let thread = message["params"]["threadId"].as_str().unwrap();
                    say(match thread {
                        "gone" => format!(r#"{{"id":{id},"error":{{}}}}"#),
                        "swapped" => format!(
                            r#"{{"id":{id},"result":{{"thread":{{"id":"else","preview":"p","name":"Wrong"}}}}}}"#
                        ),
                        _ => format!(
                            r#"{{"id":{id},"result":{{"thread":{{"id":"{thread}","source":"vscode","preview":"private","name":"Title of {thread}"}}}}}}"#
                        ),
                    });
                }
                _ => {}
            }
        }
        std::process::exit(0);
    }

    fn session(provider: Provider, id: &str) -> SessionKey {
        SessionKey {
            provider,
            session_id: SessionId::new(id).unwrap(),
        }
    }

    fn command(behaviour: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "codex_server::tests::app_server_stand_in",
                "--nocapture",
            ])
            .env(SERVER, behaviour);
        command
    }

    fn run(behaviour: &str, sessions: &[SessionKey]) -> Result<CodexReading, CodexReadError> {
        read(
            command(behaviour),
            sessions,
            Duration::from_secs(10),
            &AtomicBool::new(false),
        )
    }

    #[test]
    fn a_reading_has_the_current_limits_and_the_titles_asked_for() {
        let named = session(Provider::Codex, "t-1");
        let reading = run(
            "normal",
            &[
                session(Provider::Claude, "never-asked"),
                session(Provider::Codex, "gone"),
                session(Provider::Codex, "swapped"),
                named.clone(),
            ],
        )
        .unwrap();
        let usage = reading.usage.unwrap();
        assert_eq!(usage.provider, Provider::Codex);
        assert_eq!(usage.source, UsageSource::Account);
        // The weekly window's reset time has passed, so its value is not current.
        assert_eq!(usage.windows().len(), 1);
        assert_eq!(usage.windows()[0].period, UsagePeriod::FIVE_HOURS);
        assert_eq!(usage.windows()[0].used.hundredths(), 1_200);
        assert_eq!(
            reading.titles,
            [(named, SessionTitle::new("Title of t-1").unwrap())]
        );
    }

    #[test]
    fn one_conversation_is_looked_up_without_any_other_question() {
        let look = |behaviour, id| {
            thread_of(
                command(behaviour),
                &SessionId::new(id).unwrap(),
                Duration::from_secs(10),
            )
        };
        let found = look("normal", "t-1").unwrap().unwrap();
        assert!(found.in_editor);
        assert_eq!(look("normal", "gone"), Ok(None));
        assert_eq!(look("normal", "swapped"), Ok(None));
        assert_eq!(look("quits", "t-1"), Err(CodexReadError::Protocol));
    }

    #[test]
    fn limits_without_a_plan_or_an_owner_are_not_used() {
        let usage = |behaviour| run(behaviour, &[]).unwrap().usage;
        assert_eq!(usage("api-key"), Err(NoCodexLimits::NoPlan));
        // Taken for "no plan" once (2026-12-23) although the account had one. It is tried again.
        for unclear in ["unowned", "no-account", "account-refused"] {
            assert_eq!(usage(unclear), Err(NoCodexLimits::Unavailable), "{unclear}");
        }
    }

    #[test]
    fn a_failing_server_is_an_error_and_never_a_reading() {
        for behaviour in ["quits", "refuses", "floods"] {
            assert_eq!(
                run(behaviour, &[]),
                Err(CodexReadError::Protocol),
                "{behaviour}"
            );
        }
        let missing = Command::new("klauvie-no-such-program");
        let flag = AtomicBool::new(false);
        assert_eq!(
            read(missing, &[], Duration::from_secs(1), &flag),
            Err(CodexReadError::Start)
        );
    }

    #[test]
    fn a_silent_server_times_out_and_a_stubborn_one_is_stopped() {
        let flag = AtomicBool::new(false);
        let started = Instant::now();
        assert_eq!(
            read(command("silent"), &[], Duration::from_millis(500), &flag),
            Err(CodexReadError::Timeout)
        );
        // This one ignores its closed input. `read` returns only after the process is gone.
        assert_eq!(
            read(command("stubborn"), &[], Duration::from_millis(500), &flag),
            Err(CodexReadError::Timeout)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_cancelled_reading_ends_at_once() {
        let flag = AtomicBool::new(true);
        let started = Instant::now();
        assert_eq!(
            read(command("silent"), &[], Duration::from_secs(20), &flag),
            Err(CodexReadError::Cancelled)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        let read = CodexRead::spawn(command("silent"), Vec::new(), READ_BUDGET).unwrap();
        let flag = Arc::clone(&read.cancelled);
        drop(read);
        assert!(flag.load(Ordering::Acquire));
    }

    #[test]
    fn account_keys_differ_by_user_and_workspace_and_hide_both() {
        let key = |user, workspace| account_key(user, workspace).unwrap();
        assert_eq!(key("u", "w"), key("u", "w"));
        assert_ne!(key("u", "w"), key("u2", "w"));
        assert_ne!(key("u", "w"), key("u", "w2"));
        assert_ne!(key("ab", "c"), key("b", "ca"));
    }

    #[test]
    fn the_newest_extension_is_found_by_number_and_never_outside_its_folder() {
        assert_eq!(
            extension_version("openai.chatgpt-26.1215.61830-win32-x64"),
            Some(vec![26, 1215, 61830])
        );
        assert_eq!(extension_version("openai.codex-audio-26.1215.61830"), None);
        assert_eq!(extension_version("openai.chatgpt-latest"), None);

        let home = tempfile::tempdir().unwrap();
        assert_eq!(find_codex_program(home.path()), None);
        let extensions = home.path().join(".vscode/extensions");
        for version in ["9.1.1", "26.2.1", "26.10.1"] {
            let program = extensions
                .join(format!("openai.chatgpt-{version}-win32-x64"))
                .join(PROGRAM);
            fs::create_dir_all(program.parent().unwrap()).unwrap();
            fs::write(program, b"").unwrap();
        }
        // Newer, but without a program for this computer.
        fs::create_dir_all(extensions.join("openai.chatgpt-27.0.0-darwin-arm64")).unwrap();
        let found = find_codex_program(home.path()).unwrap();
        assert!(found.to_string_lossy().contains("26.10.1"), "{found:?}");
    }
}
