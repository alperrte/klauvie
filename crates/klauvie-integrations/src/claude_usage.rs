//! One short reading of the plan's usage through the Claude Code program the user already has.
//! Klauvie starts it without a conversation, sends the two calls in
//! [`klauvie_adapters::ControlCall`] and closes it again. No user message is ever written, so no
//! model runs. The program signs in by itself; Klauvie never sees its credentials.

use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

use klauvie_adapters::{
    ClaudeUsage, ControlCall, ControlIncoming, parse_control, usage_fetched_at,
};
use klauvie_domain::{Provider, UsageAccount, UsageReport, UsageSource};

use crate::provider_read::{
    Connection, NoLimits, ProviderRead, ProviderReadError, find_program, quiet_command,
};

/// A reading normally takes well under a second.
const READ_BUDGET: Duration = Duration::from_secs(20);
#[cfg(windows)]
const PROGRAM: &str = "resources/native-binary/claude.exe";
#[cfg(not(windows))]
const PROGRAM: &str = "resources/native-binary/claude";
pub(crate) const EXTENSION: &str = "anthropic.claude-code-";
const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";
/// Where Claude Code notes when it last got the usage from the account.
const STATE_FILE: &str = ".claude.json";
/// It keeps a little about every project, so it grows with use.
const MAX_STATE_BYTES: u64 = 32 * 1024 * 1024;
/// Claude Code answers from its copy for a while instead of asking the account again. An older
/// copy means that the account could not be asked.
const MAX_COPY_AGE: Duration = Duration::from_secs(10 * 60);

/// The newest installed Claude Code program of the user's VS Code extension.
pub fn find_claude_program(home: &Path) -> Option<PathBuf> {
    find_program(home, EXTENSION, PROGRAM)
}

pub type ClaudeRead = ProviderRead<Result<UsageReport, NoLimits>>;

impl ClaudeRead {
    /// `configuration` is the Claude folder the user approved and `account` its key, so the
    /// reading is about the account of exactly those sessions.
    pub fn start(
        program: &Path,
        home: &Path,
        configuration: &Path,
        account: UsageAccount,
    ) -> io::Result<Self> {
        let command = usage_command(program, home, configuration);
        let state = state_file(home, configuration);
        Self::spawn(move |cancelled| read(command, &state, account, READ_BUDGET, cancelled))
    }
}

fn usage_command(program: &Path, home: &Path, configuration: &Path) -> Command {
    let mut command = quiet_command(program);
    command.args([
        "--output-format",
        "stream-json",
        "--verbose",
        "--input-format",
        "stream-json",
        // Nothing of the user's setup runs: no tools, no settings and so no hooks, no servers.
        "--tools=",
        "--setting-sources=",
        "--strict-mcp-config",
        // The reading is no conversation and leaves none behind.
        "--no-session-persistence",
    ]);
    // A Klauvie started from a Claude terminal must not pass that session or its key on.
    for (name, _) in std::env::vars_os() {
        if belongs_to_a_session(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }
    command
        .env("ENABLE_CLAUDEAI_MCP_SERVERS", "false")
        // Not CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC, which covers these three: it also keeps
        // the program from asking the account, and the answer is then an old copy.
        .env("DISABLE_TELEMETRY", "1")
        .env("DISABLE_ERROR_REPORTING", "1")
        .env("DISABLE_AUTOUPDATER", "1");
    // Named only when it is not the default: the variable also moves the sign-in file.
    if !same_folder(configuration, &home.join(".claude")) {
        command.env(CONFIG_DIR, configuration);
    }
    // Its own folder, so no project of the user's is ever opened.
    if let Some(folder) = program.parent() {
        command.current_dir(folder);
    }
    command
}

/// Beside the default folder, but inside any other.
fn state_file(home: &Path, configuration: &Path) -> PathBuf {
    if same_folder(configuration, &home.join(".claude")) {
        home.join(STATE_FILE)
    } else {
        configuration.join(STATE_FILE)
    }
}

/// None when the file is missing, too large or no longer says it.
fn fetched_at(state: &Path) -> Option<SystemTime> {
    let mut content = Vec::new();
    File::open(state)
        .ok()?
        .take(MAX_STATE_BYTES + 1)
        .read_to_end(&mut content)
        .ok()?;
    if content.len() as u64 > MAX_STATE_BYTES {
        return None;
    }
    usage_fetched_at(&content)
}

fn same_folder(one: &Path, other: &Path) -> bool {
    one == other
        || matches!((one.canonicalize(), other.canonicalize()), (Ok(one), Ok(other)) if one == other)
}

fn belongs_to_a_session(variable: &str) -> bool {
    let name = variable.to_ascii_uppercase();
    name.starts_with("CLAUDE") || name.starts_with("ANTHROPIC")
}

fn read(
    command: Command,
    state: &Path,
    account: UsageAccount,
    budget: Duration,
    cancelled: &AtomicBool,
) -> Result<Result<UsageReport, NoLimits>, ProviderReadError> {
    let mut program = Connection::open(command, budget, cancelled)?;
    let mut usage = ClaudeUsage::default();
    for (id, call) in [(1, ControlCall::Initialize), (2, ControlCall::ReadUsage)] {
        program.send(&call.line(id))?;
        usage = program
            .next(|line| match parse_control(line) {
                Ok(ControlIncoming::Reply(answered, reply)) if answered == id => Some(reply),
                _ => None,
            })?
            // Refused: this version does not know the call.
            .ok_or(ProviderReadError::Protocol)?;
    }
    // Ended first, so everything it had to note is in the file.
    drop(program);
    Ok(report(usage, account, fetched_at(state), SystemTime::now()))
}

/// The values count from when Claude Code got them, not from when it repeated them. Values
/// without that time, or with one too long ago, are not shown as the current ones.
fn report(
    usage: ClaudeUsage,
    account: UsageAccount,
    fetched_at: Option<SystemTime>,
    now: SystemTime,
) -> Result<UsageReport, NoLimits> {
    if usage.plan_limits == Some(false) {
        return Err(NoLimits::NoPlan);
    }
    let read_at = fetched_at
        .filter(|at| now.duration_since(*at).is_ok_and(|age| age <= MAX_COPY_AGE))
        .ok_or(NoLimits::Unavailable)?;
    let windows = usage
        .limits
        .into_iter()
        .filter_map(|limit| limit.window(read_at))
        .collect();
    UsageReport::new(
        Provider::Claude,
        account,
        UsageSource::Account,
        read_at,
        windows,
    )
    .ok_or(NoLimits::Unavailable)
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        io::{BufRead, Write},
        time::Instant,
    };

    use klauvie_adapters::ClaudeLimit;
    use klauvie_domain::{UsagePeriod, UsedShare};

    use super::*;

    const PROGRAM: &str = "KLAUVIE_TEST_CLAUDE_PROGRAM";

    /// Not a test: the other half of the tests below. They start this test program again with
    /// `PROGRAM` set, and it then plays Claude Code on its standard streams.
    #[test]
    fn claude_stand_in() {
        let Ok(behaviour) = std::env::var(PROGRAM) else {
            return;
        };
        let say = |line: String| {
            let mut out = io::stdout().lock();
            writeln!(out, "{line}").unwrap();
            out.flush().unwrap();
        };
        for line in io::stdin().lock().lines() {
            let message: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
            // Anything but a control request would reach a model.
            assert_eq!(message["type"], "control_request");
            let id = message["request_id"].as_str().unwrap();
            let answer = |fields: &str| {
                say(format!(
                    r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"{id}","response":{{{fields}}}}}}}"#
                ));
            };
            match (
                message["request"]["subtype"].as_str().unwrap(),
                behaviour.as_str(),
            ) {
                ("initialize", "quits") => std::process::exit(3),
                ("initialize", "silent") => {}
                ("initialize", _) => {
                    say(r#"{"type":"system","subtype":"init"}"#.into());
                    answer(r#""account":{"email":"a@b.example"}"#);
                }
                ("get_usage", "refuses") => say(format!(
                    r#"{{"type":"control_response","response":{{"subtype":"error","request_id":"{id}","error":"unknown"}}}}"#
                )),
                ("get_usage", "api-key") => {
                    answer(r#""rate_limits_available":false,"rate_limits":null"#);
                }
                ("get_usage", "unreachable") => {
                    answer(r#""rate_limits_available":true,"rate_limits":null"#);
                }
                ("get_usage", "changed") => answer(r#""limits":[{"percent":5}]"#),
                ("get_usage", _) => answer(
                    r#""rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":0,"resets_at":null},"seven_day":{"utilization":24,"utilization_precise":23.3,"resets_at":"2001-01-01T00:00:00Z"}}"#,
                ),
                (other, _) => panic!("unexpected call {other}"),
            }
        }
        std::process::exit(0);
    }

    fn account() -> UsageAccount {
        UsageAccount::new(&"ab".repeat(32)).unwrap()
    }

    fn run(
        behaviour: &str,
        budget: Duration,
    ) -> Result<Result<UsageReport, NoLimits>, ProviderReadError> {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "claude_usage::tests::claude_stand_in",
                "--nocapture",
            ])
            .env(PROGRAM, behaviour);
        let folder = tempfile::tempdir().unwrap();
        let state = folder.path().join(STATE_FILE);
        fs::write(&state, copy_from(SystemTime::now())).unwrap();
        read(command, &state, account(), budget, &AtomicBool::new(false))
    }

    fn copy_from(at: SystemTime) -> String {
        let at = at.duration_since(SystemTime::UNIX_EPOCH).unwrap();
        format!(
            r#"{{"cachedUsageUtilization":{{"fetchedAtMs":{}}}}}"#,
            at.as_millis()
        )
    }

    #[test]
    fn a_reading_has_the_current_windows_of_the_approved_configuration() {
        let usage = run("normal", Duration::from_secs(10)).unwrap().unwrap();
        assert_eq!(usage.provider, Provider::Claude);
        assert_eq!(usage.source, UsageSource::Account);
        assert_eq!(usage.account, account());
        // The weekly window's reset time has passed, so its value is not current.
        assert_eq!(usage.windows().len(), 1);
        assert_eq!(usage.windows()[0].period, UsagePeriod::FIVE_HOURS);
        assert_eq!(usage.windows()[0].used.hundredths(), 0);
        assert_eq!(usage.windows()[0].resets_at, None);
    }

    #[test]
    fn a_repeated_copy_keeps_its_own_time_and_an_old_one_is_no_reading() {
        let now = SystemTime::now();
        let ask = |fetched_at| {
            let usage = ClaudeUsage {
                plan_limits: Some(true),
                limits: vec![ClaudeLimit {
                    period: UsagePeriod::WEEK,
                    used: UsedShare::from_hundredths(2_330).unwrap(),
                    resets_at: None,
                }],
            };
            report(usage, account(), fetched_at, now)
        };
        let recent = now - Duration::from_secs(120);
        assert_eq!(ask(Some(recent)).unwrap().read_at, recent);
        for unusable in [
            None,
            Some(now - MAX_COPY_AGE - Duration::from_secs(1)),
            Some(now + Duration::from_secs(60)),
        ] {
            assert_eq!(ask(unusable), Err(NoLimits::Unavailable));
        }
    }

    #[test]
    fn the_time_comes_from_the_state_file_of_the_same_configuration() {
        let home = tempfile::tempdir().unwrap();
        let default = home.path().join(".claude");
        let other = home.path().join("other");
        assert_eq!(
            state_file(home.path(), &default),
            home.path().join(STATE_FILE)
        );
        assert_eq!(state_file(home.path(), &other), other.join(STATE_FILE));

        let state = home.path().join(STATE_FILE);
        assert_eq!(fetched_at(&state), None);
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_182_000);
        fs::write(&state, copy_from(at)).unwrap();
        assert_eq!(fetched_at(&state), Some(at));
    }

    #[test]
    fn the_program_may_ask_the_account_but_sends_nothing_about_itself() {
        let command = usage_command(
            &Path::new("extension").join("claude"),
            Path::new("home"),
            &Path::new("home").join(".claude"),
        );
        let set = |name: &str| {
            command
                .get_envs()
                .any(|(key, value)| key == name && value.is_some())
        };
        assert!(!set("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"));
        for off in [
            "DISABLE_TELEMETRY",
            "DISABLE_ERROR_REPORTING",
            "DISABLE_AUTOUPDATER",
        ] {
            assert!(set(off), "{off}");
        }
    }

    #[test]
    fn only_a_clear_answer_means_no_plan() {
        for (behaviour, expected) in [
            ("api-key", NoLimits::NoPlan),
            ("unreachable", NoLimits::Unavailable),
            ("changed", NoLimits::Unavailable),
        ] {
            assert_eq!(
                run(behaviour, Duration::from_secs(10)),
                Ok(Err(expected)),
                "{behaviour}"
            );
        }
    }

    #[test]
    fn a_failing_program_is_an_error_and_never_a_reading() {
        for behaviour in ["quits", "refuses"] {
            assert_eq!(
                run(behaviour, Duration::from_secs(10)),
                Err(ProviderReadError::Protocol),
                "{behaviour}"
            );
        }
        let started = Instant::now();
        assert_eq!(
            run("silent", Duration::from_millis(500)),
            Err(ProviderReadError::Timeout)
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn only_another_configuration_is_named_to_the_program() {
        let home = Path::new("home");
        let program = Path::new("extension").join("claude");
        let named = |configuration: &Path| {
            usage_command(&program, home, configuration)
                .get_envs()
                .find(|(name, value)| *name == CONFIG_DIR && value.is_some())
                .map(|(_, value)| PathBuf::from(value.unwrap()))
        };
        assert_eq!(named(&home.join(".claude")), None);
        assert_eq!(named(Path::new("other")), Some("other".into()));
        assert!(belongs_to_a_session("ANTHROPIC_API_KEY"));
        assert!(belongs_to_a_session("claudecode"));
        assert!(!belongs_to_a_session("PATH"));
    }

    /// Asks the real account of whoever runs it, once: `cargo test -p klauvie-integrations
    /// the_installed_program -- --ignored --nocapture`.
    #[test]
    #[ignore = "starts the installed Claude Code and asks for the real plan usage"]
    fn the_installed_program_answers_without_a_conversation() {
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        let program = find_claude_program(&home).expect("Claude Code extension");
        let started = Instant::now();
        let usage = read(
            usage_command(&program, &home, &home.join(".claude")),
            &state_file(&home, &home.join(".claude")),
            account(),
            READ_BUDGET,
            &AtomicBool::new(false),
        );
        println!("{:?}\n{usage:#?}", started.elapsed());
        assert!(usage.unwrap().is_ok());
    }
}
