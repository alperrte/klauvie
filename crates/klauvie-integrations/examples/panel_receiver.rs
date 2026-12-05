#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{
        env, io,
        path::Path,
        time::{Duration, Instant},
    };

    use klauvie_core::RegistryLimits;
    use klauvie_domain::{ConfigurationId, Provider};
    use klauvie_integrations::{Configuration, EventReceiver, Scope};
    use klauvie_ipc::Endpoint;
    use tokio::{runtime::Builder, time::timeout};

    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "panel_receiver <claude|codex> <temporary configuration directory> <user|project>",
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
    if args.next().is_some() {
        return Err(usage().into());
    }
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
    let mut receiver = EventReceiver::new(RegistryLimits::default(), vec![(provider, id)])?;
    Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let mut endpoint = Endpoint::bind()?;
            let until = Instant::now() + Duration::from_secs(120);
            let mut notices = 0;
            let mut transport_errors = 0;
            eprintln!("Isolated receiver ready for 120 seconds.");
            while Instant::now() < until {
                match timeout(
                    until.saturating_duration_since(Instant::now()),
                    receiver.receive_once(&mut endpoint, |_| notices += 1),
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
                    "test_session={label} configuration_present={} workspace_present={}",
                    snapshot.session.metadata.configuration.is_some(),
                    snapshot.session.metadata.workspace.is_some()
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
            Ok::<(), io::Error>(())
        })?;
    Ok(())
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("This fixture receiver requires Windows named pipes.");
    std::process::ExitCode::FAILURE
}
