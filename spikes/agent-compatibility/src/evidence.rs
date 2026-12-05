use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    process,
    time::{SystemTime, UNIX_EPOCH},
};

use agent_compatibility::{Event, EventType, Provider, discovery::ConfigurationId};
use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    VsCodeTerminal,
    VsCodePanel,
}

#[derive(Serialize)]
struct Evidence {
    provider: Provider,
    surface: Surface,
    configuration: String,
    session: Option<String>,
    working_directory: Option<String>,
    event_type: EventType,
    observed_unix_ms: u64,
}

pub fn capture(
    event: &Event,
    surface: Surface,
    configuration: &ConfigurationId,
    profile: Option<&str>,
    key_path: &Path,
    report_dir: &Path,
) -> io::Result<()> {
    let key = read_key(key_path)?;
    let provider = match configuration.provider {
        Provider::Claude => b"claude".as_slice(),
        Provider::Codex => b"codex".as_slice(),
    };
    let observed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let record = Evidence {
        provider: configuration.provider,
        surface,
        configuration: pseudonym(
            &key,
            b"configuration",
            &[
                provider,
                configuration.directory.as_os_str().as_encoded_bytes(),
                profile.unwrap_or_default().as_bytes(),
            ],
        ),
        session: event
            .session_id
            .as_deref()
            .map(|id| pseudonym(&key, b"session", &[provider, id.as_bytes()])),
        working_directory: event
            .cwd
            .as_deref()
            .map(|path| pseudonym(&key, b"cwd", &[path.as_bytes()])),
        event_type: event.event_type,
        observed_unix_ms: observed.as_millis().try_into().map_err(io::Error::other)?,
    };
    let mut bytes = serde_json::to_vec(&record)?;
    bytes.push(b'\n');
    let path = report_dir.join(format!(
        "event-{}-{}.json",
        observed.as_nanos(),
        process::id()
    ));
    let mut file = File::create_new(&path)?;
    if let Err(error) = file.write_all(&bytes) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

fn read_key(path: &Path) -> io::Result<[u8; blake3::KEY_LEN]> {
    let mut file = File::open(path)?;
    let mut key = [0; blake3::KEY_LEN];
    file.read_exact(&mut key)?;
    if file.read(&mut [0])? != 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(key)
}

fn pseudonym(key: &[u8; blake3::KEY_LEN], domain: &[u8], parts: &[&[u8]]) -> String {
    let mut hash = blake3::Hasher::new_keyed(key);
    hash.update(b"klauvie-kl002\0").update(domain).update(b"\0");
    for part in parts {
        hash.update(&(part.len() as u64).to_le_bytes()).update(part);
    }
    hash.finalize().to_hex().to_string()
}
