#![forbid(unsafe_code)]

use std::{
    env,
    io::{self, Read, Write},
};

use klauvie_adapters::{
    MAX_HOOK_BYTES, configuration_from_argument, encode_observation, parse_hook,
};
use klauvie_domain::{ConfigurationId, Provider};

// The encoder shortens notification content until the observation fits this size, so every
// observation it produces also fits one IPC message.
const _: () = assert!(klauvie_adapters::MAX_OBSERVATION_BYTES <= klauvie_ipc::MAX_MESSAGE_BYTES);

fn main() {
    let mut args = env::args_os().skip(1);
    let provider = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("claude") => Provider::Claude,
        Some("codex") => Provider::Codex,
        _ => return,
    };
    let outcome = match args.next() {
        None => forward(provider, None),
        Some(flag) if flag == "--configuration" => {
            if let Some(id) = args
                .next()
                .as_deref()
                .and_then(|value| value.to_str())
                .and_then(configuration_from_argument)
                && args.next().is_none()
            {
                forward(provider, Some(id))
            } else {
                HookOutcome::InvalidArguments
            }
        }
        _ => HookOutcome::InvalidArguments,
    };
    if env::var_os("KLAUVIE_HOOK_DIAGNOSTICS").as_deref() == Some(std::ffi::OsStr::new("1")) {
        let _ = writeln!(io::stderr().lock(), "klauvie-hook: {}", outcome.label());
    }
    // Codex accepts neutral JSON for Stop. Claude observes exit zero and empty stdout.
    if provider == Provider::Codex {
        let _ = writeln!(io::stdout().lock(), "{{}}");
    }
}

enum HookOutcome {
    InvalidArguments,
    StdinError,
    InvalidInput,
    InvalidObservation,
    Delivery(klauvie_ipc::Delivery),
}

impl HookOutcome {
    fn label(&self) -> &'static str {
        use klauvie_ipc::{Ack, Delivery};
        match self {
            Self::InvalidArguments => "invalid_arguments",
            Self::StdinError => "stdin_error",
            Self::InvalidInput => "invalid_input",
            Self::InvalidObservation => "invalid_observation",
            Self::Delivery(delivery) => match delivery {
                Delivery::Acknowledged(Ack::Accepted) => "accepted",
                Delivery::Acknowledged(Ack::Durable) => "durable",
                Delivery::Acknowledged(Ack::Queued) => "queued",
                Delivery::Acknowledged(Ack::DurableDuplicate) => "durable_duplicate",
                Delivery::Acknowledged(Ack::Duplicate) => "duplicate",
                Delivery::Acknowledged(Ack::Rejected) => "rejected",
                Delivery::Acknowledged(Ack::Busy) | Delivery::Busy => "busy",
                Delivery::Acknowledged(Ack::Healthy) => "healthy",
                Delivery::Unavailable => "unavailable",
                Delivery::Unsupported => "unsupported",
                Delivery::Timeout => "timeout",
                Delivery::UnknownDelivery => "unknown_delivery",
            },
        }
    }
}

fn forward(provider: Provider, configuration: Option<ConfigurationId>) -> HookOutcome {
    let mut input = Vec::new();
    if io::stdin()
        .lock()
        .take(MAX_HOOK_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .is_err()
    {
        return HookOutcome::StdinError;
    }
    let Ok(mut event) = parse_hook(provider, &input) else {
        return HookOutcome::InvalidInput;
    };
    #[cfg(all(windows, feature = "panel-validation"))]
    if event.kind != klauvie_adapters::HookKind::Stop {
        return HookOutcome::InvalidObservation;
    }
    #[cfg(all(windows, feature = "panel-validation"))]
    let Some((scope, folder)) = panel_route(event.workspace.as_ref().map(|id| id.as_str())) else {
        return HookOutcome::InvalidObservation;
    };
    drop(input);
    event.configuration = configuration;
    let Ok(observation) = encode_observation(&event) else {
        return HookOutcome::InvalidObservation;
    };
    #[cfg(all(windows, feature = "panel-validation"))]
    {
        let outcome = HookOutcome::Delivery(scope.forward(&observation));
        record_ack(&folder, outcome.label());
        outcome
    }
    #[cfg(not(all(windows, feature = "panel-validation")))]
    HookOutcome::Delivery(klauvie_ipc::forward(&observation))
}

#[cfg(all(windows, feature = "panel-validation"))]
fn panel_route(cwd: Option<&str>) -> Option<(klauvie_ipc::PanelScope, std::path::PathBuf)> {
    use std::path::{Path, PathBuf};

    let temporary = env::temp_dir().canonicalize().ok()?;
    let executable = env::current_exe().ok()?.canonicalize().ok()?;
    let parent = executable.parent()?;
    let file = parent.join("panel-scope.txt");
    let (scope, folder) = if parent.starts_with(&temporary) && file.try_exists().ok()? {
        let mut scope = String::new();
        std::fs::File::open(&file)
            .ok()?
            .take(34)
            .read_to_string(&mut scope)
            .ok()?;
        (scope.trim().to_owned(), parent.to_owned())
    } else {
        (
            env::var("KLAUVIE_PANEL_SCOPE").ok()?,
            PathBuf::from(env::var_os("KLAUVIE_PANEL_EVIDENCE")?),
        )
    };
    let folder = folder.canonicalize().ok()?;
    let workspace = folder.join("workspace").canonicalize().ok()?;
    if folder == temporary
        || !folder.starts_with(&temporary)
        || !workspace.starts_with(&folder)
        || Path::new(cwd?).canonicalize().ok()? != workspace
    {
        return None;
    }
    Some((klauvie_ipc::PanelScope::new(&scope).ok()?, folder))
}

#[cfg(all(windows, feature = "panel-validation"))]
fn record_ack(folder: &std::path::Path, label: &str) {
    if let Ok(mut file) = std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(folder.join("ack.txt"))
    {
        let _ = writeln!(file, "{label}");
    }
}
