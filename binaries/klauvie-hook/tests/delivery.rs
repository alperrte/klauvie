use std::{
    io::Write,
    process::{Child, Command, Stdio},
};

fn spawn(provider: &str, configuration: &str, payload: &str) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_klauvie-hook"))
        .env_remove("KLAUVIE_HOOK_DIAGNOSTICS")
        .args([provider, "--configuration", configuration])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    child
}

fn neutral(child: Child, provider: &str) {
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    if provider == "claude" {
        assert!(result.stdout.is_empty());
    } else {
        assert_eq!(String::from_utf8(result.stdout).unwrap().trim(), "{}");
    }
}

#[cfg(windows)]
fn through_shell(mut shell: Command, payload: &str) -> Child {
    let mut child = shell
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    child
}

#[test]
fn malformed_payloads_never_leak_or_block_the_provider() {
    let id = "1".repeat(64);
    neutral(spawn("claude", &id, "{SYNTHETIC_CONTENT_MARKER"), "claude");
    neutral(spawn("codex", &id, "{SYNTHETIC_CONTENT_MARKER"), "codex");
}

#[cfg(windows)]
#[test]
fn fixture_hook_processes_reach_one_registry_over_windows_pipe() {
    use klauvie_core::{NotificationKind, RegistryLimits};
    use klauvie_domain::{
        AgentState, AttentionKind, ConfigurationId, Provider, SessionId, SessionKey,
    };
    use klauvie_integrations::{Action, Configuration, HookPlan, Scope};
    use klauvie_integrations::{
        EventReceiver, PanelCapability, PanelTrust, ReceiverHealth, probe_receiver,
    };
    use klauvie_ipc::Endpoint;
    use std::time::{Duration, Instant};
    use std::{fs, os::windows::process::CommandExt};
    use tokio::{runtime::Builder, time::timeout};

    let id = "a".repeat(64);
    let config = ConfigurationId::new(&id).unwrap();
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        let mut endpoint = Endpoint::bind().unwrap();
        let mut receiver = EventReceiver::new(
            RegistryLimits { sessions: 4, ..RegistryLimits::default() },
            vec![
                PanelTrust::approve(Provider::Claude, config.clone(), vec![
                    PanelCapability::Stop, PanelCapability::ClaudeWrite,
                    PanelCapability::ClaudeAskUserQuestion, PanelCapability::ClaudePermissionRequest,
                ], true).unwrap(),
                PanelTrust::approve(Provider::Codex, config.clone(), vec![PanelCapability::Stop], true).unwrap(),
            ],
        ).unwrap();
        let probe = tokio::task::spawn_blocking(probe_receiver);
        timeout(Duration::from_secs(2), receiver.receive_once(&mut endpoint, |_| panic!("health produced an event")))
            .await.unwrap().unwrap();
        assert_eq!(probe.await.unwrap(), ReceiverHealth::Authenticated);
        assert_eq!(receiver.registry().sessions().len(), 0);

        let shared = r#"{"hook_event_name":"Stop","session_id":"shared","cwd":"C:\\Synthetic","last_assistant_message":"SYNTHETIC_CONTENT_MARKER"}"#;
        let separate = r#"{"hook_event_name":"Stop","session_id":"separate","cwd":"C:\\Synthetic"}"#;
        let activity = r#"{"hook_event_name":"PreToolUse","session_id":"shared","cwd":"C:\\Synthetic","tool_name":"Bash","tool_input":{"command":"SYNTHETIC_CONTENT_MARKER"}}"#;
        let permission = r#"{"hook_event_name":"PermissionRequest","session_id":"shared","cwd":"C:\\Synthetic"}"#;
        let missing = r#"{"hook_event_name":"Stop","cwd":"C:\\Synthetic"}"#;
        let mut notices = Vec::new();

        let claude = spawn("claude", &id, shared);
        let codex = spawn("codex", &id, shared);
        for _ in 0..2 {
            timeout(Duration::from_secs(2), receiver.receive_once(&mut endpoint, |item| notices.push(item)))
                .await.unwrap().unwrap();
        }
        neutral(claude, "claude");
        neutral(codex, "codex");

        for (provider, body) in [("codex", separate), ("codex", shared), ("codex", activity), ("codex", permission), ("codex", missing)] {
            let child = spawn(provider, &id, body);
            timeout(Duration::from_secs(2), receiver.receive_once(&mut endpoint, |item| notices.push(item)))
                .await.unwrap().unwrap();
            neutral(child, provider);
        }
        assert_eq!(receiver.registry().sessions().len(), 3);
        assert_eq!(receiver.registry().unassociated_events().len(), 1);
        assert_eq!(notices.len(), 4);
        assert!(notices.iter().all(|n| n.kind == NotificationKind::ReadyToReview));
        assert!(notices.windows(2).all(|pair| pair[0].receipt_order < pair[1].receipt_order));
        let codex_key = SessionKey { provider: Provider::Codex, session_id: SessionId::new("shared").unwrap() };
        let codex = receiver.registry().get(&codex_key).unwrap();
        assert_eq!(codex.session.state, AgentState::ReadyToReview);
        assert_eq!(codex.session.metadata.configuration.as_ref(), Some(&config));
        assert_eq!(codex.history().len(), 4);
        assert!(codex.history().all(|event| !format!("{event:?}").contains("SYNTHETIC_CONTENT_MARKER")));

        let question = r#"{"hook_event_name":"PreToolUse","session_id":"shared","tool_name":"AskUserQuestion","tool_input":{"question":"SYNTHETIC_CONTENT_MARKER"}}"#;
        let mut claude_notices = Vec::new();
        for body in [question, permission, permission, shared] {
            let child = spawn("claude", &id, body);
            timeout(Duration::from_secs(2), receiver.receive_once(&mut endpoint, |item| claude_notices.push(item.kind)))
                .await.unwrap().unwrap();
            neutral(child, "claude");
        }
        assert_eq!(claude_notices, [
            NotificationKind::NeedsAttention(AttentionKind::Question),
            NotificationKind::NeedsAttention(AttentionKind::Permission),
            NotificationKind::NeedsAttention(AttentionKind::Permission),
            NotificationKind::ReadyToReview,
        ]);

        // Exercise HookPlan's actual command through both launch shapes used by Codex.
        let scratch = tempfile::tempdir().unwrap();
        let folder = scratch.path().join("Unicode araç test");
        fs::create_dir(&folder).unwrap();
        let forwarder = folder.join("klauvie-hook.exe");
        fs::copy(env!("CARGO_BIN_EXE_klauvie-hook"), &forwarder).unwrap();
        let settings = Configuration::from_directory(Provider::Codex, Scope::User, scratch.path()).unwrap();
        HookPlan::prepare(&settings, Action::Install, &forwarder, &[])
            .unwrap().apply(true).unwrap();
        let hooks: serde_json::Value = serde_json::from_slice(&fs::read(settings.hooks_path()).unwrap()).unwrap();
        let command = hooks["hooks"]["Stop"][0]["hooks"][0]["command"].as_str().unwrap();
        // A session of its own: the first valid cwd of "shared" stays (DEC-025), and this part checks
        // that a Unicode cwd survives both shell launch shapes intact.
        let body = r#"{"hook_event_name":"Stop","session_id":"shell","cwd":"C:\\Sentetik çalışma","last_assistant_message":"SYNTHETIC_CONTENT_MARKER"}"#;
        let shell_key = SessionKey { provider: Provider::Codex, session_id: SessionId::new("shell").unwrap() };
        let powershell = |script: &str| {
            let mut cmd = Command::new("powershell.exe");
            cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"])
                .arg(format!("{script}\nif ($?) {{ exit 0 }}\nif ($LASTEXITCODE) {{ exit $LASTEXITCODE }}\nexit 1"));
            cmd
        };
        let legacy = format!("\"{}\" codex --configuration {}", forwarder.display(), settings.wire_id());
        let result = through_shell(powershell(&legacy), body).wait_with_output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());

        // The first start of PowerShell and of a freshly copied, unsigned exe pays one-off OS costs
        // (image loading, real-time scanning) that can exceed the delivery guard below. Pay them here,
        // outside the guard, so the guard measures only the hook's delivery. A malformed payload
        // makes the forwarder exit without any IPC.
        assert!(powershell("$null").output().unwrap().status.success());
        let warm = through_shell(Command::new(&forwarder), "{").wait_with_output().unwrap();
        assert!(warm.status.success() && warm.stderr.is_empty());

        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/d", "/c"]).raw_arg(format!("\"{command}\""));
        for mut shell in [powershell(command), cmd] {
            shell.env("KLAUVIE_HOOK_DIAGNOSTICS", "1");
            let child = through_shell(shell, body);
            // As long as Codex itself waits for the hook: starting the shell alone can pass three
            // seconds on a busy computer.
            timeout(Duration::from_secs(10), receiver.receive_once(&mut endpoint, |_| panic!("unapproved configuration")))
                .await.unwrap().unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success());
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "{}");
            assert_eq!(String::from_utf8_lossy(&output.stderr).trim(), "klauvie-hook: accepted");
            let snapshot = receiver.registry().get(&shell_key).unwrap();
            assert_eq!(snapshot.session.metadata.configuration.as_ref().unwrap().as_str(), settings.wire_id());
            assert_eq!(snapshot.session.metadata.workspace.as_ref().unwrap().as_str(), r"C:\Sentetik çalışma");
        }

        drop(endpoint);
        let started = Instant::now();
        neutral(spawn("codex", &id, shared), "codex");
        let elapsed = started.elapsed();
        eprintln!("Offline hook subprocess: {elapsed:?}");
        assert!(elapsed < Duration::from_secs(2));
        let mut shell = powershell(command);
        shell.env("KLAUVIE_HOOK_DIAGNOSTICS", "1");
        let offline = through_shell(shell, body).wait_with_output().unwrap();
        assert!(offline.status.success());
        assert_eq!(String::from_utf8_lossy(&offline.stdout).trim(), "{}");
        assert_eq!(String::from_utf8_lossy(&offline.stderr).trim(), "klauvie-hook: unavailable");

        use klauvie_integrations::{EventCoordinator, PersistentEventReceiver};
        use klauvie_ipc::{Ack, IPC_BUDGET};
        use klauvie_storage::{NotificationView, Storage};
        let path = scratch.path().join("persistent");
        let writer = EventCoordinator::start(Storage::open(&path).unwrap(), RegistryLimits::default()).unwrap();
        let trust = PanelTrust::approve(Provider::Codex, config, vec![PanelCapability::Stop], true).unwrap();
        let persistent = PersistentEventReceiver::new(writer, vec![trust]);
        let mut endpoint = Endpoint::bind().unwrap();
        let diagnostic = |payload| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_klauvie-hook"));
            command.args(["codex", "--configuration", &id]).env("KLAUVIE_HOOK_DIAGNOSTICS", "1");
            through_shell(command, payload)
        };
        let normal = r#"{"hook_event_name":"UserPromptSubmit","session_id":"persistent","prompt":"SYNTHETIC_CONTENT_MARKER"}"#;
        let assert_outcome = |child: Child, name: &str| {
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success());
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "{}");
            assert_eq!(String::from_utf8_lossy(&output.stderr).trim(), format!("klauvie-hook: {name}"));
        };

        let child = diagnostic(normal);
        persistent.receive_once(&mut endpoint).await.unwrap();
        assert_outcome(child, "queued");
        let end = r#"{"hook_event_name":"Stop","session_id":"persistent","last_assistant_message":"SYNTHETIC_CONTENT_MARKER"}"#;
        let started = Instant::now();
        let child = diagnostic(end);
        persistent.receive_once(&mut endpoint).await.unwrap();
        assert_outcome(child, "durable");
        eprintln!("Windows P2 process-to-durable ACK with a P3 predecessor: {:?}", started.elapsed());

        let child = diagnostic(end);
        let lost = endpoint.receive_async(|body| {
            let receiver = &persistent;
            async move {
                let (ack, _) = receiver.accept_authenticated(&body, std::time::SystemTime::now()).await.unwrap();
                assert_eq!(ack, Ack::Durable);
                tokio::time::sleep(IPC_BUDGET * 2).await;
                ack
            }
        }).await;
        assert_eq!(lost.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
        assert_outcome(child, "unknown_delivery");
        drop(endpoint);
        persistent.into_coordinator().shutdown().unwrap();
        let storage = Storage::open(&path).unwrap();
        let records = storage.events_after(None, None, 10).unwrap();
        assert_eq!(records.len(), 3);
        assert!(matches!(records[0].kind, klauvie_domain::EventKind::Activity(_)));
        assert_eq!(records[1].kind, klauvie_domain::EventKind::Stop);
        let notices = storage.notifications_after(NotificationView::History, None, 10).unwrap();
        assert_eq!(notices.len(), 2);
        assert_eq!(notices[1].receipt_order, records[2].receipt_order);
    });
}
