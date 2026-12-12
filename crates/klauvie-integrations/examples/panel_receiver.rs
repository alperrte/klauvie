#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq)]
struct Options {
    seconds: u64,
    trust: Option<String>,
}

#[cfg(any(windows, test))]
impl Options {
    fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> Option<Self> {
        let mut options = Self {
            seconds: 45,
            trust: None,
        };
        let mut explicit_duration = false;
        while let Some(arg) = args.next() {
            match arg.to_str()? {
                "--seconds" if !explicit_duration => {
                    options.seconds = args.next()?.to_str()?.parse().ok()?;
                    if !(1..=120).contains(&options.seconds) {
                        return None;
                    }
                    explicit_duration = true;
                }
                "--trust-stop" | "--trust-claude-panel" | "--trust-codex-p1"
                    if options.trust.is_none() =>
                {
                    options.trust = arg.into_string().ok();
                }
                _ => return None,
            }
        }
        Some(options)
    }
}

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        env, io,
        path::Path,
        time::{Duration, Instant},
    };

    use klauvie_core::RegistryLimits;
    use klauvie_domain::{ConfigurationId, Provider};
    use klauvie_integrations::{Configuration, EventReceiver, PanelCapability, PanelTrust, Scope};
    use klauvie_ipc::Endpoint;
    use tokio::{runtime::Builder, time::timeout};

    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "panel_receiver <claude|codex> <temporary configuration directory> <user|project> [--seconds 1..120] [--trust-stop|--trust-claude-panel|--trust-codex-p1]",
        )
    };
    let mut args = env::args_os().skip(1);
    let provider = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("claude") => Provider::Claude,
        Some("codex") => Provider::Codex,
        _ => return Err(usage().into()),
    };
    let dir = args.next().ok_or_else(usage)?;
    let scope = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("user") => Scope::User,
        Some("project") => Scope::Project,
        _ => return Err(usage().into()),
    };
    let options = Options::parse(args).ok_or_else(usage)?;
    let capabilities = match options.trust.as_deref() {
        None => vec![],
        Some("--trust-stop") => vec![PanelCapability::Stop],
        Some("--trust-claude-panel") if provider == Provider::Claude => vec![
            PanelCapability::Stop,
            PanelCapability::ClaudeWrite,
            PanelCapability::ClaudePermissionRequest,
            PanelCapability::ClaudeAskUserQuestion,
        ],
        Some("--trust-codex-p1") if provider == Provider::Codex => vec![
            PanelCapability::Stop,
            PanelCapability::CodexPermissionRequest,
            PanelCapability::CodexRequestUserInput,
        ],
        _ => return Err(usage().into()),
    };
    let root = env::temp_dir().canonicalize()?;
    let configuration = Configuration::from_directory(provider, scope, Path::new(&dir))?;
    if configuration.directory == root || !configuration.directory.starts_with(&root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the configuration must be inside the temporary directory",
        )
        .into());
    }
    let id = ConfigurationId::new(&configuration.wire_id())?;
    let trust = PanelTrust::approve(provider, id.clone(), capabilities, options.trust.is_some());
    let limits = RegistryLimits::default();
    let mut receiver = EventReceiver::new(limits, trust.into_iter().collect())?;
    Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let mut endpoint = Endpoint::bind()?;
            let until = Instant::now() + Duration::from_secs(options.seconds);
            let mut notice_details = Vec::new();
            let mut notices = 0;
            let mut transport_errors = 0;
            eprintln!("Isolated receiver ready for {} seconds.", options.seconds);
            while Instant::now() < until {
                match timeout(
                    until.saturating_duration_since(Instant::now()),
                    receiver.receive_once(&mut endpoint, |notice| {
                        notices += 1;
                        if notice_details.len() < limits.sessions * limits.events_per_session {
                            notice_details.push((notice.receipt_order, notice.kind));
                        }
                    }),
                )
                .await
                {
                    Ok(Ok(_)) => {}
                    Ok(Err(_)) => transport_errors += 1,
                    Err(_) => break,
                }
            }
            let registry = receiver.registry();
            println!(
                "sessions={} records={} unassociated={} notices={} transport_errors={}",
                registry.sessions().len(),
                registry
                    .sessions()
                    .map(|snapshot| snapshot.history().len())
                    .sum::<usize>(),
                registry.unassociated_events().len(),
                notices,
                transport_errors,
            );
            for (index, snapshot) in registry.sessions().enumerate() {
                let label = index + 1;
                println!(
                    "test_session={label} configuration_matches={} workspace_present={} state={:?} verified_this_run={}",
                    snapshot.session.metadata.configuration.as_ref() == Some(&id),
                    snapshot.session.metadata.workspace.is_some(),
                    snapshot.session.state,
                    snapshot.verified_this_run
                );
                for record in snapshot.history() {
                    println!(
                        "test_session={label} receipt={} kind={:?}",
                        record.receipt_order, record.kind
                    );
                }
            }
            for record in registry.unassociated_events() {
                println!(
                    "test_session=unassociated receipt={} kind={:?}",
                    record.receipt_order, record.kind
                );
            }
            for (receipt, kind) in notice_details {
                println!(
                    "notice receipt={receipt} priority={:?} kind={kind:?}",
                    kind.priority()
                );
            }
            Ok::<(), io::Error>(())
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Options;

    #[test]
    fn example_requires_explicit_trust_and_bounds_duration() {
        let parse = |args: &[&str]| Options::parse(args.iter().copied().map(Into::into));
        assert_eq!(
            parse(&[]),
            Some(Options {
                seconds: 45,
                trust: None
            })
        );
        let chosen = parse(&["--trust-stop", "--seconds", "120"]).unwrap();
        assert_eq!(chosen.seconds, 120);
        assert_eq!(chosen.trust.as_deref(), Some("--trust-stop"));
        for args in [
            &["--seconds"][..],
            &["--seconds", "0"],
            &["--seconds", "121"],
            &["--seconds", "1", "--seconds", "2"],
            &["--trust-stop", "--trust-claude-panel", "--trust-codex-p1"],
        ] {
            assert!(parse(args).is_none());
        }
    }
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("This fixture receiver requires Windows named pipes.");
    std::process::ExitCode::FAILURE
}
