use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use klauvie_domain::Provider::{Claude, Codex};
use klauvie_integrations::{
    Action, Change, Configuration, ConnectionEvidence, ConnectionHealth, DiscoveryInput,
    HealthCheck, HookError, HookPlan, PanelCapability, PanelTrust, ReceiverHealth, Scope, discover,
};
use serde_json::{Value, json};
use tempfile::TempDir;

fn fixture() -> (TempDir, Configuration, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join(".claude");
    fs::create_dir(&target).unwrap();
    let config = Configuration::from_directory(Claude, Scope::User, &target).unwrap();
    let exe = root.path().join("klauvie-hook.exe");
    fs::write(&exe, b"synthetic forwarder path").unwrap();
    (root, config, exe)
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[cfg(feature = "panel-validation")]
#[test]
fn panel_plan_preserves_approval_and_creates_only_one_stop_in_a_fresh_file() {
    let (root, claude, exe) = fixture();
    let directory = root.path().join(".codex");
    fs::create_dir(&directory).unwrap();
    let codex = Configuration::from_directory(Codex, Scope::User, &directory).unwrap();
    for config in [claude, codex] {
        let path = config.hooks_path();
        let result = HookPlan::prepare_panel_stop(&config, &exe)
            .unwrap()
            .apply(false);
        assert_eq!(
            result.unwrap_err().to_string(),
            HookError::ApprovalRequired.to_string()
        );
        assert!(!path.exists());
        HookPlan::prepare_panel_stop(&config, &exe)
            .unwrap()
            .apply(true)
            .unwrap();
        let written = read(&path);
        let hooks = written["hooks"].as_object().unwrap();
        assert_eq!(hooks.len(), 1);
        let stop = hooks["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 1);
        assert_eq!(stop[0]["hooks"].as_array().unwrap().len(), 1);
        assert!(matches!(
            HookPlan::prepare_panel_stop(&config, &exe),
            Err(HookError::ConflictingHook)
        ));
        assert_eq!(read(&path), written);
    }
}

#[test]
fn discovery_queries_only_expected_directories_and_deduplicates() {
    let (root, config, _) = fixture();
    let custom = root.path().join("codex-custom");
    let standard = root.path().join(".codex");
    fs::create_dir(&custom).unwrap();
    fs::create_dir(&standard).unwrap();
    let input = DiscoveryInput {
        home: Some(root.path().into()),
        claude_config_dir: Some(config.directory.clone()),
        codex_home: Some(custom.clone()),
        explicit: vec![
            (Claude, config.directory.clone()),
            (Codex, custom),
            (Claude, root.path().join("missing")),
        ],
        ..Default::default()
    };
    let found = discover(&input).configurations;
    assert_eq!(found.len(), 3);
    assert!(found.contains(&config));
    assert!(!config.hooks_path().exists());
}

#[test]
fn install_requires_consent_preserves_existing_hooks_and_is_idempotent() {
    let (_root, config, exe) = fixture();
    let path = config.hooks_path();
    let prior = br#"{"extra":{"numeric":9999999999999999999999999},"hooks":{"Stop":[{"hooks":[{"type":"command","command":"other-hook"}]}]}}"#;
    fs::write(&path, prior).unwrap();
    assert!(matches!(
        HookPlan::prepare(&config, Action::Install, &exe, &[])
            .unwrap()
            .apply(false),
        Err(HookError::ApprovalRequired)
    ));
    assert_eq!(fs::read(&path).unwrap(), prior);
    let change = HookPlan::prepare(&config, Action::Install, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let Change::Updated {
        backup: Some(backup),
    } = change
    else {
        panic!("missing backup");
    };
    assert_eq!(fs::read(backup).unwrap(), prior);
    let mut changed = read(&path);
    assert_eq!(
        changed["hooks"]["Stop"][0]["hooks"][0]["command"],
        "other-hook"
    );
    assert_eq!(
        changed["extra"],
        serde_json::from_slice::<Value>(prior).unwrap()["extra"]
    );
    assert_eq!(
        HookPlan::prepare(&config, Action::Install, &exe, &[])
            .unwrap()
            .apply(true)
            .unwrap(),
        Change::Unchanged
    );

    changed["later"] = json!({"user":true});
    fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
    HookPlan::prepare(&config, Action::Uninstall, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let removed = read(&path);
    assert_eq!(removed["later"], changed["later"]);
    assert_eq!(removed["hooks"]["Stop"].as_array().unwrap().len(), 1);
}

#[test]
fn stale_plans_and_conflicting_sources_never_overwrite_settings() {
    let (root, config, exe) = fixture();
    let plan = HookPlan::prepare(&config, Action::Install, &exe, &[]).unwrap();
    fs::write(config.hooks_path(), br#"{"user_change":true}"#).unwrap();
    assert!(matches!(plan.apply(true), Err(HookError::ConcurrentChange)));
    assert_eq!(read(&config.hooks_path())["user_change"], true);

    HookPlan::prepare(&config, Action::Install, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let project_dir = root.path().join("project/.claude");
    fs::create_dir_all(&project_dir).unwrap();
    let project = Configuration::from_directory(Claude, Scope::Project, &project_dir).unwrap();
    assert!(matches!(
        HookPlan::prepare(&project, Action::Install, &exe, &[config]),
        Err(HookError::ConflictingHook)
    ));
    assert!(!project.hooks_path().exists());
}

#[test]
fn repair_keeps_the_original_toml_and_refuses_malformed_or_modified_hooks() {
    let (root, _, exe) = fixture();
    let dir = root.path().join(".codex");
    fs::create_dir(&dir).unwrap();
    let config = Configuration::from_directory(Codex, Scope::User, &dir).unwrap();
    let path = config.hooks_path();
    let toml = dir.join("config.toml");
    fs::write(&toml, "model = 'fixture' # preserve comment\n").unwrap();
    fs::write(&path, "{ broken").unwrap();
    assert!(matches!(
        HookPlan::prepare(&config, Action::Repair, &exe, &[]),
        Err(HookError::InvalidSettings)
    ));
    fs::remove_file(&path).unwrap();
    HookPlan::prepare(&config, Action::Repair, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    assert_eq!(
        fs::read_to_string(&toml).unwrap(),
        "model = 'fixture' # preserve comment\n"
    );
    let mut edited = read(&path);
    edited["hooks"]["Stop"][0]["hooks"][0]["timeout"] = json!(9);
    fs::write(&path, serde_json::to_vec(&edited).unwrap()).unwrap();
    assert!(matches!(
        HookPlan::prepare(&config, Action::Uninstall, &exe, &[]),
        Err(HookError::ConflictingHook)
    ));
    assert_eq!(read(&path), edited);
}

#[test]
fn codex_repair_migrates_only_the_exact_legacy_hook() {
    let (root, _, exe) = fixture();
    let config = Configuration::from_directory(Codex, Scope::User, root.path()).unwrap();
    let path = config.hooks_path();
    let other = json!({"hooks":[{"type":"command","command":"other-hook"}]});
    let legacy = json!({"hooks":[{"type":"command","command":format!("\"{}\" codex --configuration {}", exe.display(), config.wire_id()),"timeout":2,"statusMessage":"Klauvie managed local hook v1"}]});
    let before = json!({"hooks":{"Stop":[other,legacy]}});
    fs::write(&path, serde_json::to_vec(&before).unwrap()).unwrap();
    assert!(matches!(
        HookPlan::prepare(&config, Action::Install, &exe, &[]),
        Err(HookError::ConflictingHook)
    ));
    let repair = HookPlan::prepare(&config, Action::Repair, &exe, &[]).unwrap();
    assert!(matches!(
        repair.apply(false),
        Err(HookError::ApprovalRequired)
    ));
    assert_eq!(read(&path), before);

    let Change::Updated {
        backup: Some(backup),
    } = HookPlan::prepare(&config, Action::Repair, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap()
    else {
        panic!("legacy backup missing")
    };
    assert_eq!(read(&backup), before);
    let mut updated = read(&path);
    assert_eq!(updated["hooks"]["Stop"][0], other);
    let handler = &mut updated["hooks"]["Stop"][1]["hooks"][0];
    let command = handler["command"].as_str().unwrap();
    assert!(command.contains(r"\System32\WindowsPowerShell\v1.0\powershell.exe -NoLogo"));
    assert!(handler.get("commandWindows").is_none());
    handler["commandWindows"] = json!("different-command");
    fs::write(&path, serde_json::to_vec(&updated).unwrap()).unwrap();
    assert!(matches!(
        HookPlan::prepare(&config, Action::Repair, &exe, &[]),
        Err(HookError::ConflictingHook)
    ));
}

/// Codex starts the hook through PowerShell, which alone took 0.7 to 1 second on an idle
/// computer. With the first limit of 2 seconds a live `SubagentStop` got lost.
#[test]
fn codex_hooks_get_time_to_start_and_a_repair_renews_the_short_limit() {
    let (root, _, exe) = fixture();
    let config = Configuration::from_directory(Codex, Scope::User, root.path()).unwrap();
    let path = config.hooks_path();
    HookPlan::prepare(&config, Action::Install, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let current = read(&path);
    for groups in current["hooks"].as_object().unwrap().values() {
        assert_eq!(groups[0]["hooks"][0]["timeout"], 10);
    }

    let mut short = current.clone();
    for groups in short["hooks"].as_object_mut().unwrap().values_mut() {
        groups[0]["hooks"][0]["timeout"] = json!(2);
    }
    fs::write(&path, serde_json::to_vec(&short).unwrap()).unwrap();
    // Only an approved repair changes an existing installation.
    assert!(matches!(
        HookPlan::prepare(&config, Action::Install, &exe, &[]),
        Err(HookError::ConflictingHook)
    ));
    let repair = HookPlan::prepare(&config, Action::Repair, &exe, &[]).unwrap();
    assert!(repair.changes().added.is_empty());
    assert_eq!(
        repair.changes().updated.len(),
        current["hooks"].as_object().unwrap().len()
    );
    repair.apply(true).unwrap();
    assert_eq!(read(&path), current);

    // The short version can still be removed without a repair first.
    fs::write(&path, serde_json::to_vec(&short).unwrap()).unwrap();
    HookPlan::prepare(&config, Action::Uninstall, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("klauvie-hook"));
}

fn wait(check: &mut HealthCheck) -> ConnectionHealth {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let report = check.poll();
        if report.status != ConnectionHealth::Checking {
            return report.status;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(2));
    }
}

/// A shorter time limit alone keeps a working installation connected. The repair stays an offer;
/// anything else that differs still needs it.
#[test]
fn codex_hooks_with_only_the_short_limit_stay_healthy() {
    let (root, _, exe) = fixture();
    let config = Configuration::from_directory(Codex, Scope::User, root.path()).unwrap();
    let path = config.hooks_path();
    HookPlan::prepare(&config, Action::Install, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let current = read(&path);
    let check = |document: &serde_json::Value| {
        fs::write(&path, serde_json::to_vec(document).unwrap()).unwrap();
        let mut check = HealthCheck::start(
            config.clone(),
            exe.clone(),
            vec![],
            None,
            Duration::from_secs(2),
            || ReceiverHealth::Authenticated,
        )
        .unwrap();
        let status = wait(&mut check);
        (status, check.poll().time_limit_outdated)
    };
    assert_eq!(check(&current), (ConnectionHealth::Configured, false));

    let mut short = current.clone();
    for groups in short["hooks"].as_object_mut().unwrap().values_mut() {
        groups[0]["hooks"][0]["timeout"] = json!(2);
    }
    assert_eq!(check(&short), (ConnectionHealth::Configured, true));
    assert_eq!(read(&path), short, "a check changes nothing");

    let mut missing = short.clone();
    missing["hooks"].as_object_mut().unwrap().remove("Stop");
    assert_eq!(check(&missing), (ConnectionHealth::NeedsRepair, false));

    let mut moved = short.clone();
    let handler = &mut moved["hooks"]["Stop"][0]["hooks"][0];
    let command = handler["command"].as_str().unwrap();
    handler["command"] = json!(command.replace("klauvie-hook.exe", "old\\klauvie-hook.exe"));
    assert_eq!(check(&moved), (ConnectionHealth::NeedsRepair, false));
}

#[test]
fn authenticated_probe_cannot_substitute_for_live_evidence() {
    let (_root, config, exe) = fixture();
    HookPlan::prepare(&config, Action::Install, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let mut check = HealthCheck::start(
        config.clone(),
        exe.clone(),
        vec![],
        None,
        Duration::from_secs(2),
        || ReceiverHealth::Authenticated,
    )
    .unwrap();
    assert_eq!(wait(&mut check), ConnectionHealth::Configured);
    assert!(check.poll().provider_review_may_be_required);

    let mut observation = klauvie_adapters::parse_hook(
        Claude,
        br#"{"hook_event_name":"Stop","session_id":"synthetic-health"}"#,
    )
    .unwrap();
    observation.configuration = klauvie_adapters::configuration_from_argument(&config.wire_id());
    let mut receiver = klauvie_integrations::EventReceiver::new(
        klauvie_core::RegistryLimits::default(),
        vec![
            PanelTrust::approve(
                Claude,
                observation.configuration.clone().unwrap(),
                vec![PanelCapability::Stop],
                true,
            )
            .unwrap(),
        ],
    )
    .unwrap();
    let wire = klauvie_adapters::encode_observation(&observation).unwrap();
    let attest = |receiver: &mut klauvie_integrations::EventReceiver| {
        let delivery = receiver
            .accept_authenticated(&wire, std::time::UNIX_EPOCH)
            .panel_delivery
            .unwrap();
        ConnectionEvidence::from_confirmed_panel_delivery(&config, delivery).unwrap()
    };
    let mut verified = HealthCheck::start(
        config.clone(),
        exe.clone(),
        vec![],
        Some(attest(&mut receiver)),
        Duration::from_secs(2),
        || ReceiverHealth::Authenticated,
    )
    .unwrap();
    assert_eq!(wait(&mut verified), ConnectionHealth::Verified);
    let simulated_attestation = attest(&mut receiver);
    fs::write(
        config.hooks_path(),
        format!("{}\n", fs::read_to_string(config.hooks_path()).unwrap()),
    )
    .unwrap();
    let mut check = HealthCheck::start(
        config,
        exe,
        vec![],
        Some(simulated_attestation),
        Duration::from_secs(2),
        || ReceiverHealth::Authenticated,
    )
    .unwrap();
    assert_eq!(wait(&mut check), ConnectionHealth::Configured);
}

#[test]
fn health_timeout_and_cancellation_do_not_block_other_checks() {
    let (_root, config, exe) = fixture();
    HookPlan::prepare(&config, Action::Install, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let (tx, rx) = mpsc::channel();
    let mut slow = HealthCheck::start(
        config.clone(),
        exe.clone(),
        vec![],
        None,
        Duration::from_millis(100),
        move || {
            let _ = rx.recv_timeout(Duration::from_secs(2));
            ReceiverHealth::Authenticated
        },
    )
    .unwrap();
    let mut fast = HealthCheck::start(config, exe, vec![], None, Duration::from_secs(2), || {
        ReceiverHealth::Offline
    })
    .unwrap();
    assert_eq!(wait(&mut fast), ConnectionHealth::Configured);
    assert_eq!(fast.poll().receiver, ReceiverHealth::Offline);
    assert_eq!(wait(&mut slow), ConnectionHealth::Unknown);
    slow.cancel();
    let _ = tx.send(());
    assert_eq!(slow.poll().status, ConnectionHealth::Unknown);
}

/// KL-014G.3 added `SubagentStart`, `SubagentStop`, `Interrupt` and `SessionEnd`. An install from
/// before them needs repair, and the repair only adds groups: the existing Klauvie groups and the
/// user's own hooks on the new events stay exactly as they were.
#[test]
fn repair_adds_the_lifecycle_events_next_to_existing_and_foreign_hooks() {
    let (_root, config, exe) = fixture();
    let path = config.hooks_path();
    HookPlan::prepare(&config, Action::Install, &exe, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    let mut legacy = read(&path);
    let new_events = ["SubagentStart", "SubagentStop", "Interrupt", "SessionEnd"];
    let hooks = legacy["hooks"].as_object_mut().unwrap();
    for event in new_events {
        assert!(hooks.shift_remove(event).is_some(), "{event} installed");
    }
    let foreign = json!([{"hooks":[{"type":"command","command":"users-own-session-end"}]}]);
    hooks.insert("SessionEnd".into(), foreign.clone());
    hooks.insert(
        "SessionStart".into(),
        json!([{"hooks":[{"type":"command","command":"users-own-start"}]}]),
    );
    let legacy_bytes = serde_json::to_vec_pretty(&legacy).unwrap();
    fs::write(&path, &legacy_bytes).unwrap();

    let repair = HookPlan::prepare(&config, Action::Repair, &exe, &[]).unwrap();
    assert!(repair.changes_file() && repair.keeps_backup());
    assert_eq!(repair.changes().added, new_events);
    assert!(repair.changes().updated.is_empty() && repair.changes().removed.is_empty());
    let Change::Updated {
        backup: Some(backup),
    } = repair.apply(true).unwrap()
    else {
        panic!("missing backup");
    };
    assert_eq!(fs::read(backup).unwrap(), legacy_bytes);
    let repaired = read(&path);
    for (event, groups) in legacy["hooks"].as_object().unwrap() {
        let now = repaired["hooks"][event].as_array().unwrap();
        // Every group that was there is still there, unchanged and in its place.
        assert_eq!(
            &now[..groups.as_array().unwrap().len()],
            groups.as_array().unwrap()
        );
    }
    assert_eq!(repaired["hooks"]["SessionEnd"][0], foreign[0]);
    assert_eq!(repaired["hooks"]["SessionEnd"].as_array().unwrap().len(), 2);
    for event in new_events {
        let groups = repaired["hooks"][event].as_array().unwrap();
        assert_eq!(
            groups.last().unwrap(),
            &repaired["hooks"]["Stop"].as_array().unwrap()[0],
            "{event} uses the same managed group"
        );
    }
    assert!(
        repaired["hooks"]["SessionStart"].as_array().unwrap().len() == 1,
        "Klauvie adds no SessionStart hook"
    );
    assert!(
        !HookPlan::prepare(&config, Action::Repair, &exe, &[])
            .unwrap()
            .changes_file()
    );
}
