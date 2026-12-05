use std::{
    io::Write,
    process::{Child, Command, Stdio},
};

fn spawn(provider: &str, configuration: &str, payload: &str) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_klauvie-hook"))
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
    use klauvie_domain::{AgentState, ConfigurationId, Provider, SessionId, SessionKey};
    use klauvie_integrations::{EventReceiver, ReceiverHealth, probe_receiver};
    use klauvie_ipc::Endpoint;
    use std::time::{Duration, Instant};
    use tokio::{runtime::Builder, time::timeout};

    let id = "a".repeat(64);
    let config = ConfigurationId::new(&id).unwrap();
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    runtime.block_on(async {
        let mut endpoint = Endpoint::bind().unwrap();
        let mut receiver = EventReceiver::new(
            RegistryLimits { sessions: 3, ..RegistryLimits::default() },
            vec![(Provider::Claude, config.clone()), (Provider::Codex, config.clone())],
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

        drop(endpoint);
        let started = Instant::now();
        neutral(spawn("codex", &id, shared), "codex");
        let elapsed = started.elapsed();
        eprintln!("Offline hook subprocess: {elapsed:?}");
        assert!(elapsed < Duration::from_secs(2));
    });
}
