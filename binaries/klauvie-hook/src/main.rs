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
    match args.next() {
        None => forward(provider, None),
        Some(flag) if flag == "--configuration" => {
            if let Some(id) = args
                .next()
                .as_deref()
                .and_then(|value| value.to_str())
                .and_then(configuration_from_argument)
                && args.next().is_none()
            {
                forward(provider, Some(id));
            }
        }
        _ => {}
    }
    // Codex accepts neutral JSON for Stop. Claude observes exit zero and empty stdout.
    if provider == Provider::Codex {
        let _ = writeln!(io::stdout().lock(), "{{}}");
    }
}

fn forward(provider: Provider, configuration: Option<ConfigurationId>) {
    let mut input = Vec::new();
    if io::stdin()
        .lock()
        .take(MAX_HOOK_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .is_err()
    {
        return;
    }
    let Ok(mut event) = parse_hook(provider, &input) else {
        return;
    };
    drop(input);
    event.configuration = configuration;
    if let Ok(observation) = encode_observation(&event) {
        let _ = klauvie_ipc::forward(&observation);
    }
}
