#![forbid(unsafe_code)]

use std::{
    env,
    ffi::OsString,
    io::{self, Read, Write},
    path::PathBuf,
    process::ExitCode,
};

use agent_compatibility::{
    Event, Provider,
    discovery::{ConfigurationId, DiscoveryInput, discover, valid_profile_name},
    normalize,
};
use serde::Serialize;

mod evidence;

const MAX_INPUT_BYTES: u64 = 1024 * 1024;
const USAGE: &str = "Usage: agent-compatibility <claude|codex> [--preview]";
const DISCOVERY_USAGE: &str = "Kullanım: agent-compatibility discover [--claude-dir DİZİN] [--codex-dir DİZİN] [--project DİZİN]";

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let provider = match command.as_deref().and_then(|arg| arg.to_str()) {
        Some("discover") => return run_discovery(args),
        Some("capture") => {
            capture_event(args);
            return ExitCode::SUCCESS;
        }
        Some("claude") => Provider::Claude,
        Some("codex") => Provider::Codex,
        _ => return report(USAGE),
    };
    let preview = match args.next().as_deref() {
        None => false,
        Some(flag) if flag == "--preview" && args.next().is_none() => true,
        _ => return report(USAGE),
    };

    match read_event(provider) {
        Ok(event) if preview => match write_json_line(&event) {
            Ok(()) => ExitCode::SUCCESS,
            Err(()) => report("Could not write preview."),
        },
        Err(message) if preview => report(message),
        _ => ExitCode::SUCCESS,
    }
}

fn capture_event(mut args: impl Iterator<Item = OsString>) {
    let provider = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("claude") => Provider::Claude,
        Some("codex") => Provider::Codex,
        _ => return,
    };
    let Ok(event) = read_event(provider) else {
        return;
    };
    let surface = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("terminal") => evidence::Surface::VsCodeTerminal,
        Some("panel") => evidence::Surface::VsCodePanel,
        _ => return,
    };
    let (Some(directory), Some(key_path), Some(report_dir)) =
        (args.next(), args.next(), args.next())
    else {
        return;
    };
    let profile = match args.next() {
        None => None,
        Some(flag) if flag == "--profile" && provider == Provider::Codex => {
            let Some(name) = args.next().and_then(|arg| arg.into_string().ok()) else {
                return;
            };
            if args.next().is_some() || !valid_profile_name(&name) {
                return;
            }
            Some(name)
        }
        _ => return,
    };
    let Ok(configuration) = ConfigurationId::resolve_explicit(provider, directory.as_ref()) else {
        return;
    };
    let _ = evidence::capture(
        &event,
        surface,
        &configuration,
        profile.as_deref(),
        key_path.as_ref(),
        report_dir.as_ref(),
    );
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

fn read_event(provider: Provider) -> Result<Event, &'static str> {
    let mut input = Vec::new();
    let size = io::stdin()
        .lock()
        .take(MAX_INPUT_BYTES + 1)
        .read_to_end(&mut input)
        .map_err(|_| "Could not read hook input.")?;
    if size as u64 > MAX_INPUT_BYTES {
        return Err("Hook input exceeds 1 MiB.");
    }
    normalize(provider, &input).map_err(|_| "Invalid hook JSON or payload.")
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
