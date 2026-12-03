#![forbid(unsafe_code)]

use std::{
    env,
    ffi::OsString,
    io::{self, Read, Write},
    path::PathBuf,
    process::ExitCode,
};

use agent_compatibility::{
    Provider,
    discovery::{DiscoveryInput, discover},
    normalize,
};
use serde::Serialize;

const MAX_INPUT_BYTES: u64 = 1024 * 1024;
const USAGE: &str = "Usage: agent-compatibility <claude|codex> [--preview]";
const DISCOVERY_USAGE: &str = "Kullanım: agent-compatibility discover [--claude-dir DİZİN] [--codex-dir DİZİN] [--project DİZİN]";

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let provider = match command.as_deref().and_then(|arg| arg.to_str()) {
        Some("discover") => return run_discovery(args),
        Some("claude") => Provider::Claude,
        Some("codex") => Provider::Codex,
        _ => return report(USAGE),
    };
    let preview = match args.next().as_deref() {
        None => false,
        Some(flag) if flag == "--preview" && args.next().is_none() => true,
        _ => return report(USAGE),
    };

    match read_event(provider, preview) {
        Err(message) if preview => report(message),
        _ => ExitCode::SUCCESS,
    }
}

fn run_discovery(mut args: impl Iterator<Item = OsString>) -> ExitCode {
    let mut input = DiscoveryInput {
        home: env::home_dir(),
        claude_config_dir: env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from),
        codex_home: env::var_os("CODEX_HOME").map(PathBuf::from),
        ..DiscoveryInput::default()
    };
    while let Some(option) = args.next() {
        let Some(directory) = args
            .next()
            .filter(|arg| !arg.is_empty() && !arg.as_encoded_bytes().starts_with(b"--"))
        else {
            return report(DISCOVERY_USAGE);
        };
        let directory = PathBuf::from(directory);
        match option.to_str() {
            Some("--claude-dir") => input.explicit_dirs.push((Provider::Claude, directory)),
            Some("--codex-dir") => input.explicit_dirs.push((Provider::Codex, directory)),
            Some("--project") => input.projects.push(directory),
            _ => return report(DISCOVERY_USAGE),
        }
    }
    match write_json_line(&discover(&input)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(()) => report("Keşif sonucu yazılamadı."),
    }
}

fn read_event(provider: Provider, preview: bool) -> Result<(), &'static str> {
    let mut input = Vec::new();
    let size = io::stdin()
        .lock()
        .take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut input)
        .map_err(|_| "Could not read hook input.")?;
    if size as u64 > MAX_INPUT_BYTES {
        return Err("Hook input exceeds 1 MiB.");
    }
    let event = normalize(provider, &input).map_err(|_| "Invalid hook JSON or payload.")?;
    if preview {
        write_json_line(&event).map_err(|_| "Could not write preview.")?;
    }
    Ok(())
}

fn write_json_line(value: &impl Serialize) -> Result<(), ()> {
    let mut line = serde_json::to_vec(value).map_err(|_| ())?;
    line.push(b'\n');
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(&line)
        .and_then(|()| stdout.flush())
        .map_err(|_| ())
}

fn report(message: &str) -> ExitCode {
    let _ = writeln!(io::stderr().lock(), "{message}");
    ExitCode::FAILURE
}
