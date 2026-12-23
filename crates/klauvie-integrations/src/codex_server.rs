//! One short reading of the signed-in Codex account and of conversation titles. Klauvie starts
//! the Codex program the user already has, asks its App Server the few questions in
//! [`klauvie_adapters::Call`] and closes it again. It never connects to a server another
//! program started, and no process stays behind between readings.

use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

use klauvie_adapters::{Call, CodexThread, Incoming, Reply, parse_incoming};
use klauvie_domain::{
    Provider, SessionId, SessionKey, SessionTitle, UsageAccount, UsageReport, UsageSource,
    UsageWindow,
};

use crate::provider_read::{
    Connection, NoLimits, ProviderRead, ProviderReadError, find_program, quiet_command,
};

/// Conversations whose title one reading asks for.
pub const MAX_CODEX_TITLES: usize = 8;
/// A reading normally takes about three seconds, most of it Codex asking its own service.
const READ_BUDGET: Duration = Duration::from_secs(20);
/// One conversation is looked up while the user waits.
const THREAD_BUDGET: Duration = Duration::from_secs(8);

/// Where the VS Code extension keeps its program for this computer.
#[cfg(all(windows, target_arch = "x86_64"))]
const PROGRAM: &str = "bin/windows-x86_64/codex.exe";
#[cfg(all(windows, target_arch = "aarch64"))]
const PROGRAM: &str = "bin/windows-aarch64/codex.exe";
#[cfg(not(windows))]
const PROGRAM: &str = "bin/codex";
pub(crate) const EXTENSION: &str = "openai.chatgpt-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodexReading {
    pub usage: Result<UsageReport, NoLimits>,
    pub titles: Vec<(SessionKey, SessionTitle)>,
}

/// The newest installed Codex program of the user's VS Code extension.
pub fn find_codex_program(home: &Path) -> Option<PathBuf> {
    find_program(home, EXTENSION, PROGRAM)
}

pub type CodexRead = ProviderRead<CodexReading>;

impl CodexRead {
    /// `home` is the Codex folder of the configuration the user approved, so the reading is
    /// about the account of exactly those sessions.
    pub fn start(program: &Path, home: &Path, sessions: Vec<SessionKey>) -> io::Result<Self> {
        let command = app_server(program, home);
        Self::spawn(move |cancelled| read(command, &sessions, READ_BUDGET, cancelled))
    }
}

fn app_server(program: &Path, home: &Path) -> Command {
    let mut command = quiet_command(program);
    command
        .arg("app-server")
        .env("CODEX_HOME", home)
        .current_dir(home);
    command
}

/// Starts the server and introduces Klauvie, which comes before every question.
fn connect(
    command: Command,
    budget: Duration,
    cancelled: &AtomicBool,
) -> Result<Connection<'_>, ProviderReadError> {
    const INITIALIZE: u64 = 1;

    let mut server = Connection::open(command, budget, cancelled)?;
    server.send(&Call::Initialize.line(INITIALIZE))?;
    loop {
        match server.next(reply)? {
            (INITIALIZE, Some(_)) => break,
            (INITIALIZE, None) => return Err(ProviderReadError::Protocol),
            _ => {}
        }
    }
    server.send(&Call::Initialized.line(0))?;
    Ok(server)
}

fn reply(line: &[u8]) -> Option<(u64, Option<Reply>)> {
    match parse_incoming(line) {
        Ok(Incoming::Reply(id, reply)) => Some((id, reply)),
        _ => None,
    }
}

/// What Codex itself knows about one conversation; None when it has no such conversation.
/// Blocks for a second or two and leaves no process behind.
pub fn read_codex_thread(
    program: &Path,
    home: &Path,
    session: &SessionId,
) -> Result<Option<CodexThread>, ProviderReadError> {
    thread_of(app_server(program, home), session, THREAD_BUDGET)
}

fn thread_of(
    command: Command,
    session: &SessionId,
    budget: Duration,
) -> Result<Option<CodexThread>, ProviderReadError> {
    const THREAD: u64 = 2;
    let cancelled = AtomicBool::new(false);
    let mut server = connect(command, budget, &cancelled)?;
    server.send(&Call::ReadThread(session).line(THREAD))?;
    loop {
        if let (THREAD, reply) = server.next(reply)? {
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
) -> Result<CodexReading, ProviderReadError> {
    const ACCOUNT: u64 = 2;
    const LIMITS: u64 = 3;
    const FIRST_THREAD: u64 = 10;

    let mut server = connect(command, budget, cancelled)?;
    let sessions: Vec<&SessionKey> = sessions
        .iter()
        .filter(|key| key.provider == Provider::Codex)
        .take(MAX_CODEX_TITLES)
        .collect();
    server.send(&Call::ReadAccount.line(ACCOUNT))?;
    server.send(&Call::ReadLimits.line(LIMITS))?;
    for (id, session) in (FIRST_THREAD..).zip(&sessions) {
        server.send(&Call::ReadThread(&session.session_id).line(id))?;
    }

    let (mut account, mut limits) = (None, None);
    let mut titles = Vec::new();
    let mut waiting = sessions.len();
    while account.is_none() || limits.is_none() || waiting > 0 {
        let (id, reply) = server.next(reply)?;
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

fn usage(account: Reply, limits: Reply, read_at: SystemTime) -> Result<UsageReport, NoLimits> {
    match account.plan_account {
        Some(true) => {}
        Some(false) => return Err(NoLimits::NoPlan),
        // A refused or empty answer is no statement about the plan.
        None => return Err(NoLimits::Unavailable),
    }
    // A workspace can have several members with limits of their own, so both IDs are needed.
    // With one missing the values could land on another account and are not used.
    let (Some(user), Some(workspace)) = (account.user, limits.workspace) else {
        return Err(NoLimits::Unavailable);
    };
    let windows: Vec<UsageWindow> = limits
        .limits
        .into_iter()
        .filter_map(|limit| limit.window(read_at))
        .collect();
    UsageReport::new(
        Provider::Codex,
        account_key(&user, &workspace).ok_or(NoLimits::Unavailable)?,
        UsageSource::Account,
        read_at,
        windows,
    )
    .ok_or(NoLimits::Unavailable)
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

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, Write},
        sync::{Arc, atomic::Ordering},
        thread,
        time::Instant,
    };

    use super::*;
    use crate::provider_read::MAX_LINES;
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

    fn run(behaviour: &str, sessions: &[SessionKey]) -> Result<CodexReading, ProviderReadError> {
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
        assert_eq!(look("quits", "t-1"), Err(ProviderReadError::Protocol));
    }

    #[test]
    fn limits_without_a_plan_or_an_owner_are_not_used() {
        let usage = |behaviour| run(behaviour, &[]).unwrap().usage;
        assert_eq!(usage("api-key"), Err(NoLimits::NoPlan));
        // Taken for "no plan" once (2026-12-23) although the account had one. It is tried again.
        for unclear in ["unowned", "no-account", "account-refused"] {
            assert_eq!(usage(unclear), Err(NoLimits::Unavailable), "{unclear}");
        }
    }

    #[test]
    fn a_failing_server_is_an_error_and_never_a_reading() {
        for behaviour in ["quits", "refuses", "floods"] {
            assert_eq!(
                run(behaviour, &[]),
                Err(ProviderReadError::Protocol),
                "{behaviour}"
            );
        }
        let missing = Command::new("klauvie-no-such-program");
        let flag = AtomicBool::new(false);
        assert_eq!(
            read(missing, &[], Duration::from_secs(1), &flag),
            Err(ProviderReadError::Start)
        );
    }

    #[test]
    fn a_silent_server_times_out_and_a_stubborn_one_is_stopped() {
        let flag = AtomicBool::new(false);
        let started = Instant::now();
        assert_eq!(
            read(command("silent"), &[], Duration::from_millis(500), &flag),
            Err(ProviderReadError::Timeout)
        );
        // This one ignores its closed input. `read` returns only after the process is gone.
        assert_eq!(
            read(command("stubborn"), &[], Duration::from_millis(500), &flag),
            Err(ProviderReadError::Timeout)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_cancelled_reading_ends_at_once() {
        let flag = AtomicBool::new(true);
        let started = Instant::now();
        assert_eq!(
            read(command("silent"), &[], Duration::from_secs(20), &flag),
            Err(ProviderReadError::Cancelled)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        let read =
            CodexRead::spawn(|cancelled| read(command("silent"), &[], READ_BUDGET, cancelled))
                .unwrap();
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
}
