use klauvie_domain::{ConfigurationId, Provider, SessionId, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::{HookEvent, HookKind, ParseError, configuration_from_argument};

#[derive(Serialize)]
struct Observation<'a> {
    provider: Source,
    session_id: Option<&'a str>,
    workspace: Option<&'a str>,
    configuration: Option<&'a str>,
    kind: HookKind,
}

#[derive(Serialize, Deserialize)]
enum Source {
    Claude,
    Codex,
}

pub fn encode_observation(event: &HookEvent) -> Result<Vec<u8>, ParseError> {
    serde_json::to_vec(&Observation {
        provider: match event.provider {
            Provider::Claude => Source::Claude,
            Provider::Codex => Source::Codex,
        },
        session_id: event.session_id.as_ref().map(SessionId::as_str),
        workspace: event.workspace.as_ref().map(WorkspaceId::as_str),
        configuration: event.configuration.as_ref().map(ConfigurationId::as_str),
        kind: event.kind,
    })
    .map_err(|_| ParseError::InvalidPayload)
}

pub fn decode_observation(bytes: &[u8]) -> Result<HookEvent, ParseError> {
    if bytes.len() > crate::MAX_HOOK_BYTES {
        return Err(ParseError::Oversized);
    }
    if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(ParseError::InvalidPayload);
    }
    // Use owned strings when decoding to support escaped Windows paths.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Incoming {
        provider: Source,
        session_id: Option<String>,
        workspace: Option<String>,
        configuration: Option<String>,
        kind: HookKind,
    }
    let incoming: Incoming =
        serde_json::from_slice(bytes).map_err(|_| ParseError::InvalidPayload)?;
    let provider = match incoming.provider {
        Source::Claude => Provider::Claude,
        Source::Codex => Provider::Codex,
    };
    if !valid_kind(provider, incoming.kind) {
        return Err(ParseError::InvalidPayload);
    }
    let session_id = incoming
        .session_id
        .as_deref()
        .map(SessionId::new)
        .transpose()
        .map_err(|_| ParseError::InvalidPayload)?;
    let workspace = incoming
        .workspace
        .as_deref()
        .map(WorkspaceId::new)
        .transpose()
        .map_err(|_| ParseError::InvalidPayload)?;
    Ok(HookEvent {
        provider,
        session_id,
        workspace,
        configuration: incoming
            .configuration
            .as_deref()
            .map(|id| configuration_from_argument(id).ok_or(ParseError::InvalidPayload))
            .transpose()?,
        kind: incoming.kind,
    })
}

fn valid_kind(provider: Provider, kind: HookKind) -> bool {
    use crate::Tool;
    match (provider, kind) {
        (
            Provider::Codex,
            HookKind::PostToolUseFailure(_)
            | HookKind::Notification(_)
            | HookKind::Elicitation
            | HookKind::ElicitationResult
            | HookKind::StopFailure { .. },
        ) => false,
        (Provider::Codex, HookKind::PreToolUse(tool) | HookKind::PostToolUse(tool)) => {
            matches!(tool, Tool::Bash | Tool::ApplyPatch | Tool::Other)
        }
        (
            Provider::Claude,
            HookKind::PostModelRequest
            | HookKind::Interrupt
            | HookKind::PreToolUse(Tool::ApplyPatch)
            | HookKind::PostToolUse(Tool::ApplyPatch)
            | HookKind::PostToolUseFailure(Tool::ApplyPatch),
        ) => false,
        _ => true,
    }
}
