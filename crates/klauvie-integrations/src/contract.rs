//! The fixed capability contract and the storage codes of panel trust records.
//!
//! The contract says which capability may change state and notify for a provider and a
//! declared surface. A user approval can select only what the contract allows; it never
//! widens it. See docs/DESKTOP.md, "PanelTrust: üç bağımsız kavram".

use klauvie_domain::Provider;

use crate::{PanelCapability, Scope};

/// Increase when the table in [`production_allowed`] changes. Stored with each approval.
pub const CAPABILITY_CONTRACT_VERSION: u16 = 4;

/// Where the user says the configuration's events come from. A declaration, not evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PanelSurface {
    VsCodePanel,
    Cli,
}

pub(crate) const ALL_CAPABILITIES: [PanelCapability; 8] = [
    PanelCapability::Stop,
    PanelCapability::ClaudeWrite,
    PanelCapability::ClaudePermissionRequest,
    PanelCapability::ClaudeAskUserQuestion,
    PanelCapability::CodexPermissionRequest,
    PanelCapability::CodexRequestUserInput,
    PanelCapability::Subagents,
    PanelCapability::Interrupt,
];

/// Contract version 4. `Stop` from a VS Code panel is live-verified for both providers.
/// Claude `Write`, `PermissionRequest` and `AskUserQuestion` from a VS Code panel were
/// live-verified together with the `prompt_id` turn resolution. Codex `request_user_input`
/// (its `_async` tool) from a VS Code panel is live-verified too. Codex `PermissionRequest`
/// is not verified: it stays closed until it is, and CLI surfaces allow nothing. Version 3
/// opens Claude `Subagents` from a VS Code panel: `SubagentStart` and `SubagentStop` were
/// live-verified to carry the parent session id and an agent id (KL-014G.3). `SessionEnd`
/// arrives live as well and only closes the agents a session leaves open. Version 4 opens
/// Codex `Subagents` from a VS Code panel: in two live runs every subagent's start and stop
/// arrived with an agent id under the parent session, apart from the main `Stop`. Stored
/// approvals are filtered through this function, so opening a capability never widens one.
pub fn production_allowed(
    provider: Provider,
    surface: PanelSurface,
    capability: PanelCapability,
) -> bool {
    surface == PanelSurface::VsCodePanel
        && match capability {
            PanelCapability::Stop => true,
            PanelCapability::ClaudeWrite
            | PanelCapability::ClaudePermissionRequest
            | PanelCapability::ClaudeAskUserQuestion => provider == Provider::Claude,
            PanelCapability::CodexRequestUserInput => provider == Provider::Codex,
            PanelCapability::CodexPermissionRequest => false,
            PanelCapability::Subagents => true,
            // Not verified yet: `Interrupt` (both providers) stays closed until a live test
            // opens it.
            PanelCapability::Interrupt => false,
        }
}

/// The capabilities of `capabilities` that the contract allows, in a stable order.
pub fn allowed_capabilities(
    provider: Provider,
    surface: PanelSurface,
    capabilities: &[PanelCapability],
) -> Vec<PanelCapability> {
    ALL_CAPABILITIES
        .into_iter()
        .filter(|capability| {
            capabilities.contains(capability) && production_allowed(provider, surface, *capability)
        })
        .collect()
}

fn capability_bit(capability: PanelCapability) -> u16 {
    match capability {
        PanelCapability::Stop => 1,
        PanelCapability::ClaudeWrite => 2,
        PanelCapability::ClaudePermissionRequest => 4,
        PanelCapability::ClaudeAskUserQuestion => 8,
        PanelCapability::CodexPermissionRequest => 16,
        PanelCapability::CodexRequestUserInput => 32,
        PanelCapability::Subagents => 64,
        PanelCapability::Interrupt => 128,
    }
}

pub(crate) fn encode_capabilities(capabilities: &[PanelCapability]) -> u16 {
    capabilities
        .iter()
        .fold(0, |bits, capability| bits | capability_bit(*capability))
}

/// None when a bit is unknown to this version, so a newer or damaged record is not guessed.
pub(crate) fn decode_capabilities(bits: u16) -> Option<Vec<PanelCapability>> {
    let known = encode_capabilities(&ALL_CAPABILITIES);
    (bits != 0 && bits & !known == 0).then(|| {
        ALL_CAPABILITIES
            .into_iter()
            .filter(|capability| bits & capability_bit(*capability) != 0)
            .collect()
    })
}

pub(crate) fn encode_surface(surface: PanelSurface) -> u8 {
    match surface {
        PanelSurface::VsCodePanel => 1,
        PanelSurface::Cli => 2,
    }
}

pub(crate) fn decode_surface(code: u8) -> Option<PanelSurface> {
    match code {
        1 => Some(PanelSurface::VsCodePanel),
        2 => Some(PanelSurface::Cli),
        _ => None,
    }
}

pub(crate) fn encode_scope(scope: Scope) -> u8 {
    match scope {
        Scope::User => 1,
        Scope::Project => 2,
    }
}

pub(crate) fn decode_scope(code: u8) -> Option<Scope> {
    match code {
        1 => Some(Scope::User),
        2 => Some(Scope::Project),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_four_allows_claude_panel_signals_and_codex_stop_questions_and_subagents() {
        for provider in [Provider::Claude, Provider::Codex] {
            for surface in [PanelSurface::VsCodePanel, PanelSurface::Cli] {
                for capability in ALL_CAPABILITIES {
                    assert_eq!(
                        production_allowed(provider, surface, capability),
                        surface == PanelSurface::VsCodePanel
                            && (capability == PanelCapability::Stop
                                || (provider == Provider::Codex
                                    && matches!(
                                        capability,
                                        PanelCapability::CodexRequestUserInput
                                            | PanelCapability::Subagents
                                    ))
                                || (provider == Provider::Claude
                                    && !matches!(
                                        capability,
                                        PanelCapability::CodexPermissionRequest
                                            | PanelCapability::CodexRequestUserInput
                                            | PanelCapability::Interrupt
                                    ))),
                        "{provider:?} {surface:?} {capability:?}"
                    );
                }
            }
        }
        assert_eq!(
            allowed_capabilities(
                Provider::Claude,
                PanelSurface::VsCodePanel,
                &[
                    PanelCapability::ClaudeAskUserQuestion,
                    PanelCapability::Stop,
                    PanelCapability::ClaudePermissionRequest
                ]
            ),
            [
                PanelCapability::Stop,
                PanelCapability::ClaudePermissionRequest,
                PanelCapability::ClaudeAskUserQuestion
            ]
        );
        assert_eq!(
            allowed_capabilities(
                Provider::Codex,
                PanelSurface::VsCodePanel,
                &ALL_CAPABILITIES
            ),
            [
                PanelCapability::Stop,
                PanelCapability::CodexRequestUserInput,
                PanelCapability::Subagents
            ]
        );
        // A stored Stop-only approval is never widened, and the closed bit stays filtered.
        assert_eq!(
            allowed_capabilities(
                Provider::Codex,
                PanelSurface::VsCodePanel,
                &[
                    PanelCapability::Stop,
                    PanelCapability::CodexPermissionRequest
                ]
            ),
            [PanelCapability::Stop]
        );
        assert_eq!(
            allowed_capabilities(
                Provider::Codex,
                PanelSurface::VsCodePanel,
                &[PanelCapability::Stop]
            ),
            [PanelCapability::Stop]
        );
        assert!(
            allowed_capabilities(Provider::Codex, PanelSurface::Cli, &ALL_CAPABILITIES).is_empty()
        );
    }

    #[test]
    fn codes_round_trip_and_reject_unknown_values() {
        for bits in 1..=255 {
            let decoded = decode_capabilities(bits).unwrap();
            assert_eq!(encode_capabilities(&decoded), bits);
        }
        assert_eq!(decode_capabilities(0), None);
        assert_eq!(decode_capabilities(256), None);
        assert_eq!(decode_capabilities(u16::MAX), None);
        for surface in [PanelSurface::VsCodePanel, PanelSurface::Cli] {
            assert_eq!(decode_surface(encode_surface(surface)), Some(surface));
        }
        for scope in [Scope::User, Scope::Project] {
            assert_eq!(decode_scope(encode_scope(scope)), Some(scope));
        }
        for code in [0, 3, u8::MAX] {
            assert_eq!(decode_surface(code), None);
            assert_eq!(decode_scope(code), None);
        }
    }
}
