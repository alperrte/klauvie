#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match windows::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("Manual panel validation requires Windows.");
    std::process::ExitCode::FAILURE
}

#[cfg(windows)]
mod windows {
    use klauvie_core::NotificationKind;
    use klauvie_domain::{ConfigurationId, Provider};
    use klauvie_integrations::{
        Configuration, HookPlan, Launch, PanelCapability, PanelTrust, ProviderHealth, RuntimeHost,
        RuntimePhase, Scope, SessionFreshness, ShutdownOutcome,
    };
    use klauvie_ipc::PanelScope;
    use std::{
        env, fs, io,
        path::{Path, PathBuf},
        thread,
        time::{Duration, Instant},
    };

    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn require(condition: bool, detail: &'static str) -> io::Result<()> {
        if condition {
            Ok(())
        } else {
            Err(io::Error::other(detail))
        }
    }

    fn inside(path: &Path, root: &Path) -> Result<PathBuf> {
        let path = path.canonicalize()?;
        require(
            path != root && path.starts_with(root),
            "path must be inside the disposable test directory",
        )?;
        Ok(path)
    }

    pub fn run() -> Result<()> {
        let mut args = env::args_os().skip(1);
        let mode = args.next().ok_or_else(usage)?;
        let provider = match args.next().as_deref().and_then(|name| name.to_str()) {
            Some("claude") => Provider::Claude,
            Some("codex") => Provider::Codex,
            _ => return Err(usage().into()),
        };
        let temporary = env::temp_dir().canonicalize()?;
        let root = inside(Path::new(&args.next().ok_or_else(usage)?), &temporary)?;
        let workspace = inside(&root.join("workspace"), &root)?;
        let project = mode == "install-project-approved" || mode == "listen-project";
        let config = match provider {
            Provider::Claude => Configuration::from_directory(
                provider,
                Scope::Project,
                &inside(&workspace.join(".claude"), &root)?,
            )?,
            Provider::Codex if project => Configuration::from_directory(
                provider,
                Scope::Project,
                &inside(&workspace.join(".codex"), &root)?,
            )?,
            Provider::Codex => Configuration::from_directory(
                provider,
                Scope::User,
                &inside(&root.join("config"), &root)?,
            )?,
        };
        if mode == "install-approved" || mode == "install-project-approved" {
            let forwarder = inside(Path::new(&args.next().ok_or_else(usage)?), &temporary)?;
            require(args.next().is_none(), "unexpected arguments")?;
            require(
                !config.hooks_path().try_exists()?,
                "expected a fresh test hook file",
            )?;
            let forwarder = forwarder.to_str().ok_or_else(usage)?;
            let forwarder = Path::new(forwarder.strip_prefix(r"\\?\").unwrap_or(forwarder));
            HookPlan::prepare_panel_stop(&config, forwarder)?.apply(true)?;
            println!("isolated_stop_hook_installed=true");
            return Ok(());
        }
        require(
            mode == "listen" || mode == "listen-project",
            "expected a listen or approved install mode",
        )?;
        let scope = args
            .next()
            .and_then(|value| value.into_string().ok())
            .ok_or_else(usage)?;
        require(args.next().is_none(), "unexpected arguments")?;
        let scope = PanelScope::new(&scope)?;
        let database = if provider == Provider::Codex && !project {
            root.join("sqlite-user")
        } else {
            root.join("sqlite")
        };
        let ack_file = root.join("ack.txt");
        require(
            !database.try_exists()? && !ack_file.try_exists()?,
            "expected fresh database and evidence paths",
        )?;
        let id = ConfigurationId::new(&config.wire_id())?;
        let open = || -> Result<Box<RuntimeHost>> {
            let trust =
                PanelTrust::approve(provider, id.clone(), vec![PanelCapability::Stop], true)
                    .ok_or_else(|| io::Error::other("test configuration approval required"))?;
            match RuntimeHost::launch_panel_validation(&database, scope.clone(), vec![trust])? {
                Launch::Host(host) => Ok(host),
                Launch::FocusExistingInstance => {
                    Err(io::Error::other("test runtime already owns database").into())
                }
            }
        };
        let mut host = open()?;
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        let startup = Instant::now() + Duration::from_secs(8);
        while host.health().phase != RuntimePhase::MonitoringReady {
            require(
                Instant::now() < startup,
                "isolated runtime did not become ready",
            )?;
            thread::sleep(Duration::from_millis(20));
        }
        println!("isolated_runtime_ready=true");
        println!("test_configuration={}", id.as_str());
        let deadline = Instant::now() + Duration::from_secs(600);
        let (live, ack) = loop {
            let ack = if ack_file.try_exists()? {
                fs::read_to_string(&ack_file)?
            } else {
                String::new()
            };
            if ack.ends_with('\n')
                && let Some(live) = host.next_live_notification()
            {
                break (live, ack);
            }
            require(
                Instant::now() < deadline,
                "no paired Stop and hook ACK before deadline",
            )?;
            thread::sleep(Duration::from_millis(25));
        };
        let ack = ack.trim();
        require(
            matches!(ack, "durable" | "unknown_delivery"),
            "hook did not acknowledge a durable or undetermined delivery",
        )?;
        require(
            live.session.provider == provider && live.kind == NotificationKind::ReadyToReview,
            "expected one P2 from the chosen provider",
        )?;
        let health = host.health();
        require(
            match provider {
                Provider::Claude => health.claude,
                Provider::Codex => health.codex,
            } == ProviderHealth::VerifiedPanelDelivery,
            "verified panel Stop not recorded",
        )?;
        let snapshot = runtime.block_on(host.snapshot(None, None, None))?;
        let session = snapshot
            .sessions
            .records
            .iter()
            .find(|row| row.key == live.session)
            .ok_or_else(|| io::Error::other("live session missing from SQLite"))?;
        require(
            session.freshness == SessionFreshness::LiveVerified,
            "expected LiveVerified",
        )?;
        require(
            session.metadata.configuration.as_ref() == Some(&id),
            "configuration mismatch",
        )?;
        let cwd = session
            .metadata
            .workspace
            .as_ref()
            .and_then(|value| Path::new(value.as_str()).canonicalize().ok());
        require(cwd.as_ref() == Some(&workspace), "workspace mismatch")?;
        require(
            snapshot.notifications.records.len() == 1
                && snapshot.notifications.records.iter().any(|row| {
                    row.session == live.session
                        && row.receipt_order as u64 == live.receipt_order
                        && row.kind == live.kind
                }),
            "paired P2 missing from SQLite",
        )?;
        require(
            matches!(host.shutdown()?, ShutdownOutcome::Stopped(_)),
            "shutdown still draining",
        )?;
        drop(host);
        let mut restarted = open()?;
        let snapshot = runtime.block_on(restarted.snapshot(None, None, None))?;
        require(
            snapshot
                .sessions
                .records
                .iter()
                .any(|row| row.key == live.session && row.freshness == SessionFreshness::LastKnown),
            "expected LastKnown after restart",
        )?;
        require(
            snapshot.notifications.records.len() == 1
                && snapshot.notifications.records.iter().any(|row| {
                    row.session == live.session
                        && row.receipt_order as u64 == live.receipt_order
                        && row.kind == live.kind
                }),
            "pending P2 not retained across restart",
        )?;
        require(
            restarted
                .take_silent_pending_summary()
                .is_some_and(|summary| summary.count == 1),
            "expected one silent pending record",
        )?;
        require(
            restarted.next_live_notification().is_none(),
            "old P2 was published as a live notification",
        )?;
        require(
            matches!(restarted.shutdown()?, ShutdownOutcome::Stopped(_)),
            "restarted runtime still draining",
        )?;
        println!(
            "provider={provider:?} stop=true workspace_match=true session_match=true LiveVerified=true P2=true sqlite_commit=true ack={ack} restart_LastKnown=true pending_preserved=true live_replayed=false"
        );
        Ok(())
    }

    fn usage() -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "persistent_panel <install-approved|install-project-approved|listen|listen-project> <claude|codex> <temporary provider directory> <forwarder path|scope>",
        )
    }
}
