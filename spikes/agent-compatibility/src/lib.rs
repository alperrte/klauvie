#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

pub mod discovery;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Claude,
    Codex,
}

#[derive(PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventType {
    SessionStart,
    SessionEnd,
    PermissionRequest,
    Stop,
    StopFailure,
    RateLimited,
    Notification,
    Interrupt,
    Unknown,
}

#[derive(PartialEq, Eq, Debug, Serialize)]
pub struct Event {
    pub provider: Provider,
    pub event_type: EventType,
    pub session_id: Option<String>,
    pub cwd: Option<String>,
}

impl Event {
    pub fn session_key(&self) -> Option<(Provider, &str)> {
        self.session_id.as_deref().map(|id| (self.provider, id))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidPayload;

#[derive(Deserialize)]
struct HookPayload {
    hook_event_name: String,
    session_id: Option<String>,
    cwd: Option<String>,
    error: Option<String>,
}

pub fn normalize(provider: Provider, input: &[u8]) -> Result<Event, InvalidPayload> {
    // Serde also accepts structs as positional arrays. The wire format is an object.
    let Some(b'{') = input
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
    else {
        return Err(InvalidPayload);
    };
    let payload: HookPayload = serde_json::from_slice(input).map_err(|_| InvalidPayload)?;
    let event_type = match (provider, payload.hook_event_name.as_str()) {
        (_, "SessionStart") => EventType::SessionStart,
        (_, "SessionEnd") => EventType::SessionEnd,
        (_, "PermissionRequest") => EventType::PermissionRequest,
        (_, "Stop") => EventType::Stop,
        (Provider::Claude, "StopFailure") if payload.error.as_deref() == Some("rate_limit") => {
            EventType::RateLimited
        }
        (Provider::Claude, "StopFailure") => EventType::StopFailure,
        (Provider::Claude, "Notification") => EventType::Notification,
        (Provider::Codex, "Interrupt") => EventType::Interrupt,
        _ => EventType::Unknown,
    };

    Ok(Event {
        provider,
        event_type,
        session_id: metadata(payload.session_id, 256),
        cwd: metadata(payload.cwd, 128 * 1024),
    })
}

fn metadata(value: Option<String>, max_bytes: usize) -> Option<String> {
    value.filter(|text| {
        text.len() <= max_bytes && !text.trim().is_empty() && !text.chars().any(char::is_control)
    })
}
