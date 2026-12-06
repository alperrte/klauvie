#![forbid(unsafe_code)]

use std::{
    env,
    io::{self, Read, Write},
};

use klauvie_adapters::{
    MAX_HOOK_BYTES, configuration_from_argument, encode_observation, parse_hook,
};
use klauvie_domain::{ConfigurationId, Provider};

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
    drop(input);
    event.configuration = configuration;
    let Ok(observation) = encode_observation(&event) else {
        return HookOutcome::InvalidObservation;
    };
    HookOutcome::Delivery(klauvie_ipc::forward(&observation))
}
