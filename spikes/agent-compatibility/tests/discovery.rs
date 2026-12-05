use std::{
    collections::BTreeSet,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

use agent_compatibility::{
    Provider,
    discovery::{
        AgentConfiguration, DirectoryStatus, DiscoveryInput, DiscoveryMethod, FileStatus, Scope,
        discover,
    },
};
use serde_json::Value;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let directory = env::temp_dir().join(format!(
            "klauvie-discovery-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn path(&self, suffix: &str) -> PathBuf {
        self.0.join(suffix)
    }

    fn write(&self, name: &str, contents: &[u8]) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn find<'a>(
    configurations: &'a [AgentConfiguration],
    provider: Provider,
    path: &Path,
) -> &'a AgentConfiguration {
    let canonical = fs::canonicalize(path).unwrap();
    configurations
        .iter()
        .find(|entry| entry.id.provider == provider && entry.id.directory == canonical)
        .unwrap()
}

#[test]
fn discovers_both_default_locations() {
    let scratch = Scratch::new();
    scratch.write(".claude/settings.json", b"{}");
    scratch.write(".codex/config.toml", b"model = 'synthetic'");
    let entries = discover(&DiscoveryInput {
        home: Some(scratch.0.clone()),
        ..DiscoveryInput::default()
    });
    assert_eq!(entries.len(), 2);
    for (provider, folder) in [(Provider::Claude, ".claude"), (Provider::Codex, ".codex")] {
        let entry = find(&entries, provider, &scratch.path(folder));
        assert_eq!(entry.status, DirectoryStatus::Checked);
        assert_eq!(entry.scopes, BTreeSet::from([Scope::User]));
        assert_eq!(
            entry.discovery_methods,
            BTreeSet::from([DiscoveryMethod::DefaultLocation])
        );
        assert_eq!(entry.files[0].status, FileStatus::ValidSyntax);
    }
}

#[test]
fn discovers_environment_and_multiple_explicit_directories() {
    let scratch = Scratch::new();
    for name in ["claude-personal", "claude-work", "claude-lab"] {
        scratch.write(&format!("{name}/settings.json"), b"{}");
    }
    scratch.write("codex-work/config.toml", b"model = 'synthetic'");
    let entries = discover(&DiscoveryInput {
        claude_config_dir: Some(scratch.path("claude-work")),
        codex_home: Some(scratch.path("codex-work")),
        explicit_dirs: vec![
            (Provider::Claude, scratch.path("claude-personal")),
            (Provider::Claude, scratch.path("claude-lab")),
        ],
        ..DiscoveryInput::default()
    });
    assert_eq!(entries.len(), 4);
    for (provider, path, method) in [
        (
            Provider::Claude,
            "claude-personal",
            DiscoveryMethod::ExplicitDirectory,
        ),
        (
            Provider::Claude,
            "claude-work",
            DiscoveryMethod::Environment,
        ),
        (
            Provider::Claude,
            "claude-lab",
            DiscoveryMethod::ExplicitDirectory,
        ),
        (Provider::Codex, "codex-work", DiscoveryMethod::Environment),
    ] {
        let entry = find(&entries, provider, &scratch.path(path));
        assert_eq!(entry.status, DirectoryStatus::Checked);
        assert_eq!(entry.discovery_methods, BTreeSet::from([method]));
    }
}

#[test]
fn deduplicates_directory_aliases_and_keeps_all_sources() {
    let scratch = Scratch::new();
    scratch.write(".claude/settings.json", b"{}");
    fs::create_dir(scratch.path("neighbor")).unwrap();
    let entries = discover(&DiscoveryInput {
        home: Some(scratch.0.clone()),
        claude_config_dir: Some(scratch.path("neighbor/../.claude")),
        explicit_dirs: vec![
            (Provider::Claude, scratch.path(".claude/.")),
            (Provider::Claude, scratch.path(".claude")),
        ],
        projects: vec![scratch.0.clone()],
        ..DiscoveryInput::default()
    });
    assert_eq!(entries.len(), 2);
    let entry = find(&entries, Provider::Claude, &scratch.path(".claude"));
    assert_eq!(entry.files.len(), 1);
    assert_eq!(
        entry.files[0].scopes,
        BTreeSet::from([Scope::User, Scope::Project])
    );
    assert_eq!(entry.discovery_methods.len(), 4);
}

#[test]
fn distinguishes_missing_directory_empty_directory_and_file() {
    let scratch = Scratch::new();
    fs::create_dir(scratch.path("empty")).unwrap();
    scratch.write("regular-file", b"{}");
    let entries = discover(&DiscoveryInput {
        explicit_dirs: ["absent", "empty", "regular-file"]
            .map(|path| (Provider::Claude, scratch.path(path)))
            .to_vec(),
        ..DiscoveryInput::default()
    });
    for (name, status) in [
        ("absent", DirectoryStatus::Missing),
        ("empty", DirectoryStatus::NoConfigurationFiles),
        ("regular-file", DirectoryStatus::NotDirectory),
    ] {
        let entry = entries
            .iter()
            .find(|entry| entry.id.directory.ends_with(name))
            .unwrap();
        assert_eq!(entry.status, status);
        assert!(entry.files.is_empty());
    }
}

#[test]
fn rejects_bad_json_bad_toml_and_large_settings_without_exposing_content() {
    let scratch = Scratch::new();
    scratch.write("claude/settings.json", b"{ synthetic-private");
    scratch.write("codex/config.toml", b"model = [");
    scratch.write("codex/big.config.toml", &vec![b' '; 1024 * 1024 + 1]);
    let entries = discover(&DiscoveryInput {
        explicit_dirs: vec![
            (Provider::Claude, scratch.path("claude")),
            (Provider::Codex, scratch.path("codex")),
        ],
        ..DiscoveryInput::default()
    });
    let claude = find(&entries, Provider::Claude, &scratch.path("claude"));
    let codex = find(&entries, Provider::Codex, &scratch.path("codex"));
    assert_eq!(claude.status, DirectoryStatus::FileCheckFailed);
    assert_eq!(codex.status, DirectoryStatus::FileCheckFailed);
    assert_eq!(claude.files[0].status, FileStatus::InvalidSyntax);
    assert_eq!(codex.files[0].status, FileStatus::TooLarge);
    assert_eq!(codex.files[1].status, FileStatus::InvalidSyntax);
    assert!(
        !serde_json::to_string(&entries)
            .unwrap()
            .contains("synthetic-private")
    );
}

#[test]
fn recognizes_project_layers_and_standalone_hook_files() {
    let scratch = Scratch::new();
    scratch.write("project/.claude/settings.json", b"{}");
    scratch.write("project/.claude/settings.local.json", b"{}");
    scratch.write("project/.codex/hooks.json", b"{\"hooks\":{}}");
    scratch.write("project/.codex/ignored.config.toml", b"model = 'synthetic'");
    let entries = discover(&DiscoveryInput {
        projects: vec![scratch.path("project")],
        ..DiscoveryInput::default()
    });
    let claude = find(&entries, Provider::Claude, &scratch.path("project/.claude"));
    let codex = find(&entries, Provider::Codex, &scratch.path("project/.codex"));
    assert_eq!(claude.status, DirectoryStatus::Checked);
    assert_eq!(claude.files.len(), 2);
    assert_eq!(
        claude.files[1].scopes,
        BTreeSet::from([Scope::ProjectLocal])
    );
    assert_eq!(codex.status, DirectoryStatus::Checked);
    assert_eq!(codex.files.len(), 1);
    assert_eq!(codex.files[0].name, "hooks.json");
    assert_eq!(codex.files[0].scopes, BTreeSet::from([Scope::Project]));
}

#[test]
fn cli_discovers_only_config_files_and_takes_environment_from_its_own_process() {
    let scratch = Scratch::new();
    scratch.write(
        "personal/settings.json",
        b"{\"env\":{\"SYNTHETIC\":\"private-value\"}}",
    );
    scratch.write("codex-home/first.config.toml", b"model = 'first'");
    scratch.write("codex-home/second.config.toml", b"model = 'second'");
    scratch.write("codex-home/auth.json", b"private-auth");
    scratch.write("codex-home/unrelated.backup.config.toml", b"private-backup");
    scratch.write("codex-home/nested/third.config.toml", b"private-nested");
    scratch.write("codex-explicit/config.toml", b"model = 'extra'");
    let output = Command::new(env!("CARGO_BIN_EXE_agent-compatibility"))
        .args(["discover", "--codex-dir", "codex-explicit"])
        .current_dir(&scratch.0)
        .env("HOME", &scratch.0)
        .env("USERPROFILE", &scratch.0)
        .env("CLAUDE_CONFIG_DIR", scratch.path("personal"))
        .env("CODEX_HOME", scratch.path("codex-home"))
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    let entries = result.as_array().unwrap();
    assert_eq!(entries.len(), 5);
    let raw = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "first.config.toml",
        "second.config.toml",
        "profile",
        "codex-explicit",
    ] {
        assert!(raw.contains(expected));
    }
    for excluded in [
        "auth.json",
        "backup.config.toml",
        "third.config.toml",
        "private-",
        "SYNTHETIC",
    ] {
        assert!(!raw.contains(excluded));
    }
}

fn capture(scratch: &Scratch, arguments: &[&str], input: &[u8]) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agent-compatibility"))
        .arg("capture")
        .args(arguments)
        .current_dir(&scratch.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success());
    assert!(result.stdout.is_empty());
    assert!(result.stderr.is_empty());
}

#[test]
fn capture_pseudonymizes_private_fields_and_keeps_sessions_and_profiles_distinct() {
    let scratch = Scratch::new();
    scratch.write("private-config/config.toml", b"");
    scratch.write("key", &[5; 32]);
    scratch.write("other-key", &[6; 32]);
    let event = br#"{"hook_event_name":"Stop","session_id":"private-session","cwd":"private-project","prompt":"private-prompt","last_assistant_message":"private-message","transcript_path":"private-transcript","tool_input":{"secret":"private-secret"}}"#;
    let another_session =
        br#"{"hook_event_name":"Stop","session_id":"second-session","cwd":"private-project"}"#;
    let cases = [
        ("first-private-profile", "key", "terminal", event.as_slice()),
        ("first-private-profile", "key", "panel", event.as_slice()),
        (
            "first-private-profile",
            "key",
            "terminal",
            another_session.as_slice(),
        ),
        (
            "second-private-profile",
            "key",
            "terminal",
            event.as_slice(),
        ),
        (
            "first-private-profile",
            "other-key",
            "terminal",
            event.as_slice(),
        ),
    ];
    let records: Vec<Value> = cases
        .iter()
        .enumerate()
        .map(|(index, (profile, key, surface, payload))| {
            let folder = format!("report-{index}");
            fs::create_dir(scratch.path(&folder)).unwrap();
            capture(
                &scratch,
                &[
                    "codex",
                    surface,
                    "private-config",
                    key,
                    &folder,
                    "--profile",
                    profile,
                ],
                payload,
            );
            let entries: Vec<_> = fs::read_dir(scratch.path(&folder)).unwrap().collect();
            assert_eq!(entries.len(), 1);
            let path = entries.into_iter().next().unwrap().unwrap().path();
            let contents = fs::read_to_string(path).unwrap();
            assert!(!contents.contains("private"));
            serde_json::from_str(&contents).unwrap()
        })
        .collect();
    assert_eq!(records[0].as_object().unwrap().len(), 7);
    assert_eq!(records[0]["provider"], "codex");
    assert_eq!(records[0]["surface"], "vs_code_terminal");
    assert_eq!(records[1]["surface"], "vs_code_panel");
    assert_eq!(records[0]["event_type"], "stop");
    assert!(records[0]["observed_unix_ms"].is_u64());
    for field in ["configuration", "session", "working_directory"] {
        assert_eq!(records[0][field].as_str().unwrap().len(), 64);
        assert_eq!(records[0][field], records[1][field]);
        assert_ne!(records[0][field], records[4][field]);
    }
    assert_ne!(records[0]["session"], records[2]["session"]);
    assert_eq!(
        records[0]["working_directory"],
        records[2]["working_directory"]
    );
    assert_ne!(records[0]["configuration"], records[3]["configuration"]);
}

#[test]
fn capture_silently_skips_bad_input_and_unavailable_output() {
    let scratch = Scratch::new();
    fs::create_dir(scratch.path("config")).unwrap();
    fs::create_dir(scratch.path("report")).unwrap();
    scratch.write("key", &[5; 32]);
    scratch.write("bad-key", &[6; 33]);
    let valid = br#"{"hook_event_name":"SessionStart"}"#;
    for (key, folder, input) in [
        ("key", "offline", valid.as_slice()),
        ("bad-key", "report", valid.as_slice()),
        ("key", "report", b"invalid"),
    ] {
        capture(
            &scratch,
            &["claude", "terminal", "config", key, folder],
            input,
        );
    }
    assert!(!scratch.path("offline").exists());
    assert_eq!(fs::read_dir(scratch.path("report")).unwrap().count(), 0);
}

#[test]
fn concurrent_hooks_write_separate_records_without_session_fallback() {
    let scratch = Scratch::new();
    fs::create_dir(scratch.path("config")).unwrap();
    fs::create_dir(scratch.path("report")).unwrap();
    scratch.write("key", &[5; 32]);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                capture(
                    &scratch,
                    &["claude", "panel", "config", "key", "report"],
                    br#"{"hook_event_name":"SessionEnd","cwd":"same-project"}"#,
                )
            });
        }
    });
    let records: Vec<_> = fs::read_dir(scratch.path("report")).unwrap().collect();
    assert_eq!(records.len(), 4);
    for record in records {
        let bytes = fs::read(record.unwrap().path()).unwrap();
        let event: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(event["event_type"], "session_end");
        assert!(event["session"].is_null());
    }
}
