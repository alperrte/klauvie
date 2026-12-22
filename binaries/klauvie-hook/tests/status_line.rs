//! The status line mode through the shells Claude Code uses, with the real hook process and pipe.
#![cfg(windows)]

use std::{
    fs,
    io::Write,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::Duration,
};

use klauvie_core::RegistryLimits;
use klauvie_domain::{ConfigurationId, Provider};
use klauvie_integrations::{
    Configuration, EventCoordinator, PanelCapability, PanelTrust, PersistentEventReceiver, Scope,
    StatusLineAction, StatusLinePlan,
};
use klauvie_ipc::Endpoint;
use klauvie_storage::Storage;
use tokio::{runtime::Builder, task::spawn_blocking, time::timeout};

/// Run with Git Bash or PowerShell, as Claude Code does with a status line command.
fn claude(shell: &Shell, command: &str, input: &str) -> Output {
    let mut process = match shell {
        Shell::Bash(bash) => {
            let mut process = Command::new(bash);
            process.args(["-c", command]);
            process
        }
        Shell::PowerShell => {
            let mut process = Command::new("powershell.exe");
            process.args(["-NoProfile", "-NonInteractive", "-Command", command]);
            for name in ["MSYSTEM", "SHELL", "EXEPATH"] {
                process.env_remove(name);
            }
            process
        }
    };
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = process
        .creation_flags(CREATE_NO_WINDOW)
        .env("KLAUVIE_HOOK_DIAGNOSTICS", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    child.wait_with_output().unwrap()
}

#[derive(Clone)]
enum Shell {
    Bash(PathBuf),
    PowerShell,
}

fn shells() -> Vec<Shell> {
    let bash = PathBuf::from(std::env::var_os("ProgramFiles").unwrap()).join(r"Git\bin\bash.exe");
    let mut shells = vec![Shell::PowerShell];
    if bash.is_file() {
        shells.push(Shell::Bash(bash));
    } else {
        eprintln!("Git Bash is not installed; only PowerShell was tested");
    }
    shells
}

fn install(folder: &Path, own: Option<&str>) -> (Configuration, String) {
    let settings = folder.join(".claude");
    fs::create_dir_all(&settings).unwrap();
    let forwarder = folder.join("klauvie-hook.exe");
    if !forwarder.exists() {
        fs::copy(env!("CARGO_BIN_EXE_klauvie-hook"), &forwarder).unwrap();
    }
    let configuration =
        Configuration::from_directory(Provider::Claude, Scope::User, &settings).unwrap();
    let original = own.map_or(
        serde_json::json!({}),
        |command| serde_json::json!({"statusLine": {"type": "command", "command": command}}),
    );
    fs::write(configuration.hooks_path(), original.to_string()).unwrap();
    StatusLinePlan::prepare(&configuration, StatusLineAction::Install, &forwarder)
        .unwrap()
        .apply(true)
        .unwrap();
    let written: serde_json::Value =
        serde_json::from_slice(&fs::read(configuration.hooks_path()).unwrap()).unwrap();
    let command = written["statusLine"]["command"].as_str().unwrap().into();
    (configuration, command)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

fn prints_the_same(shell: &Shell, commands: &[&str]) {
    let scratch = tempfile::tempdir().unwrap();
    // Longer than a pipe buffer, so a command that never reads it is covered too.
    let input = format!(
        r#"{{"session_id":"s","model":{{"display_name":"Opus çğ"}},"pad":"{}"}}"#,
        "x".repeat(200_000)
    );
    for own in commands {
        let before = claude(shell, own, &input);
        assert!(
            !before.stdout.is_empty(),
            "{own}: {:?}",
            text(&before.stderr)
        );
        for folder in ["araç", "with space"] {
            let folder = scratch.path().join(folder);
            let (_, command) = install(&folder, Some(own));
            let after = claude(shell, &command, &input);
            assert_eq!(
                String::from_utf8_lossy(&after.stdout),
                String::from_utf8_lossy(&before.stdout),
                "{own}"
            );
            // PowerShell reports any failing program in a wrapped command as 1.
            assert_eq!(after.status.success(), before.status.success(), "{own}");
            assert!(text(&after.stderr).contains("klauvie-hook: nothing_to_report"));
        }
    }
}

#[test]
fn a_git_bash_status_line_prints_exactly_what_it_did_before() {
    for shell in shells() {
        if matches!(shell, Shell::Bash(_)) {
            prints_the_same(
                &shell,
                &[
                    r#"head -c 60; printf ' %s|' "a  b" '*' \* "$HOME" 'q"q' "s's" \\ 'ş'"#,
                    "echo ignored-input",
                    r#"wc -c | tr -d ' '; echo err >&2; exit 3"#,
                    "echo one\necho '/c/x' # comment",
                ],
            );
        }
    }
}

#[test]
fn a_powershell_status_line_prints_exactly_what_it_did_before() {
    prints_the_same(
        &Shell::PowerShell,
        &[
            r#"$t = $input | Out-String; Write-Output ('{0} "q" *' -f $t.Trim().Length)"#,
            "Write-Output 'ignored  input'",
            "Write-Output 'x'; exit 3",
        ],
    );
}

#[test]
fn limits_reach_klauvie_through_both_shells_and_nothing_is_printed() {
    let scratch = tempfile::tempdir().unwrap();
    let resets = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3_600;
    let input = |used: u32| {
        format!(
            r#"{{"session_id":"s","cwd":"C:\\Synthetic","rate_limits":{{"five_hour":{{"used_percentage":{used},"resets_at":{resets}}}}}}}"#
        )
    };
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        let mut used = 10;
        for folder in ["araç", "with space"] {
            let folder = scratch.path().join(folder);
            fs::create_dir(&folder).unwrap();
            let (configuration, command) = install(&folder, None);
            let data = folder.join("data");
            let writer =
                EventCoordinator::start(Storage::open(&data).unwrap(), RegistryLimits::default())
                    .unwrap();
            let trust = PanelTrust::approve(
                Provider::Claude,
                ConfigurationId::new(&configuration.wire_id()).unwrap(),
                vec![PanelCapability::Stop],
                true,
            )
            .unwrap();
            let receiver = PersistentEventReceiver::new(writer, vec![trust]);
            for shell in shells() {
                used += 1;
                // Pays the one-off start costs outside the guarded delivery below.
                claude(&shell, &command, "{");
                let mut endpoint = Endpoint::bind().unwrap();
                let (sent, body) = (command.clone(), input(used));
                let child = spawn_blocking(move || claude(&shell, &sent, &body));
                timeout(Duration::from_secs(5), receiver.receive_once(&mut endpoint))
                    .await
                    .unwrap()
                    .unwrap();
                let output = child.await.unwrap();
                assert!(output.status.success());
                assert!(output.stdout.is_empty());
                assert_eq!(text(&output.stderr), "klauvie-hook: queued");
                drop(endpoint);
                for attempt in 0.. {
                    let usage = Storage::open(&data).unwrap().usage().unwrap();
                    let share = usage
                        .first()
                        .map(|account| account.windows[0].window.used.hundredths());
                    if share == Some(used as u16 * 100) {
                        break;
                    }
                    assert!(attempt < 500, "{share:?}");
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
            // Klauvie is closed: the line stays empty and Claude Code sees no failure.
            let output = claude(&Shell::PowerShell, &command, &input(50));
            assert!(output.status.success() && output.stdout.is_empty());
            assert_eq!(text(&output.stderr), "klauvie-hook: unavailable");
        }
    });
}
