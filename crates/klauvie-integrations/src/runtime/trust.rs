//! Persisted panel trust: load at startup, report for the UI and merge with attestations.

use std::{fmt, path::Path, time::SystemTime};

use klauvie_domain::{ConfigurationId, Provider};
use klauvie_storage::PanelTrustRecord;

use crate::{
    Configuration, PanelCapability, PanelTrust, Scope,
    contract::{
        ALL_CAPABILITIES, PanelSurface, allowed_capabilities, decode_capabilities, decode_scope,
        decode_surface,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelTrustValidity {
    /// The stored directory still resolves to the approved configuration.
    Valid,
    /// The directory moved, was deleted or now has another identity. The record is kept
    /// until the user removes it, but matches no event.
    NeedsReapproval,
    /// The record uses codes this version does not know. Kept, never applied.
    Unreadable,
}

/// One stored approval as the trust screen shows it. Only `active` capabilities change state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelTrustStatus {
    pub provider: Provider,
    pub configuration: ConfigurationId,
    pub scope: Option<Scope>,
    /// The user's declaration, not evidence.
    pub surface: Option<PanelSurface>,
    pub directory: String,
    pub approved_at: SystemTime,
    pub contract_version: u16,
    pub validity: PanelTrustValidity,
    /// What the user selected.
    pub selected: Vec<PanelCapability>,
    /// Selected, allowed by the current contract and valid: these produce state.
    pub active: Vec<PanelCapability>,
    /// Selected but no longer allowed by the current contract.
    pub withdrawn_by_contract: Vec<PanelCapability>,
}

/// Why an approval was refused. Nothing is stored or changed in these cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustRejection {
    /// The user did not confirm the disclosed capabilities.
    NotApproved,
    /// No `Verified` health check of this same configuration.
    HealthNotVerified,
    /// No capability, or one the contract does not allow for this provider and surface.
    CapabilityNotAllowed,
    /// The directory cannot be stored as text.
    UnsupportedDirectory,
}

impl fmt::Display for TrustRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotApproved => "panel trust was not approved",
            Self::HealthNotVerified => "configuration health is not verified",
            Self::CapabilityNotAllowed => "capability is not allowed by the contract",
            Self::UnsupportedDirectory => "configuration directory is not supported",
        })
    }
}

pub(super) fn status(record: &PanelTrustRecord) -> PanelTrustStatus {
    let scope = decode_scope(record.scope);
    let surface = decode_surface(record.surface);
    let selected = decode_capabilities(record.capabilities);
    let mut status = PanelTrustStatus {
        provider: record.provider,
        configuration: record.configuration.clone(),
        scope,
        surface,
        directory: record.directory.clone(),
        approved_at: record.approved_at,
        contract_version: record.contract_version,
        validity: PanelTrustValidity::Unreadable,
        selected: selected.clone().unwrap_or_default(),
        active: Vec::new(),
        withdrawn_by_contract: Vec::new(),
    };
    let (Some(scope), Some(surface), Some(selected)) = (scope, surface, selected) else {
        return status;
    };
    let allowed = allowed_capabilities(record.provider, surface, &selected);
    status.withdrawn_by_contract = selected
        .iter()
        .copied()
        .filter(|capability| !allowed.contains(capability))
        .collect();
    // The identity is recomputed from the directory, so a moved or replaced directory
    // cannot inherit the approval.
    let same = Configuration::from_directory(record.provider, scope, Path::new(&record.directory))
        .is_ok_and(|configuration| configuration.wire_id() == record.configuration.as_str());
    if same {
        status.validity = PanelTrustValidity::Valid;
        status.active = allowed;
    } else {
        status.validity = PanelTrustValidity::NeedsReapproval;
    }
    status
}

/// Attestations first, then valid persisted approvals; the same key unites capabilities.
pub(super) fn merge(explicit: &[PanelTrust], persisted: &[PanelTrustStatus]) -> Vec<PanelTrust> {
    let mut merged = explicit.to_vec();
    for status in persisted {
        if status.validity != PanelTrustValidity::Valid || status.active.is_empty() {
            continue;
        }
        if let Some(existing) = merged.iter_mut().find(|trust| {
            trust.provider() == status.provider && *trust.configuration() == status.configuration
        }) {
            let united: Vec<_> = ALL_CAPABILITIES
                .into_iter()
                .filter(|capability| {
                    existing.capabilities().contains(capability)
                        || status.active.contains(capability)
                })
                .collect();
            if let Some(trust) = existing.restricted(united) {
                *existing = trust;
            }
        } else if let Some(trust) = PanelTrust::approve(
            status.provider,
            status.configuration.clone(),
            status.active.clone(),
            true,
        ) {
            merged.push(trust);
        }
    }
    merged
}

/// Production attestations are limited to the contract as declared for a VS Code panel.
#[cfg(any(windows, test))]
pub(super) fn within_contract(explicit: Vec<PanelTrust>) -> Vec<PanelTrust> {
    explicit
        .into_iter()
        .filter_map(|trust| {
            trust.restricted(allowed_capabilities(
                trust.provider(),
                PanelSurface::VsCodePanel,
                trust.capabilities(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(byte: char) -> ConfigurationId {
        ConfigurationId::new(&byte.to_string().repeat(64)).unwrap()
    }

    fn trust(configuration: ConfigurationId, capabilities: Vec<PanelCapability>) -> PanelTrust {
        PanelTrust::approve(Provider::Claude, configuration, capabilities, true).unwrap()
    }

    fn persisted(configuration: ConfigurationId, validity: PanelTrustValidity) -> PanelTrustStatus {
        PanelTrustStatus {
            provider: Provider::Claude,
            configuration,
            scope: Some(Scope::User),
            surface: Some(PanelSurface::VsCodePanel),
            directory: "unused".into(),
            approved_at: SystemTime::UNIX_EPOCH,
            contract_version: 1,
            validity,
            selected: vec![PanelCapability::Stop],
            active: vec![PanelCapability::Stop],
            withdrawn_by_contract: Vec::new(),
        }
    }

    #[test]
    fn production_attestations_keep_only_contract_capabilities() {
        let codex = |configuration, capabilities| {
            PanelTrust::approve(Provider::Codex, configuration, capabilities, true).unwrap()
        };
        let filtered = within_contract(vec![
            codex(
                id('a'),
                vec![PanelCapability::Stop, PanelCapability::ClaudeWrite],
            ),
            codex(id('b'), vec![PanelCapability::ClaudePermissionRequest]),
            trust(
                id('c'),
                vec![
                    PanelCapability::Stop,
                    PanelCapability::ClaudePermissionRequest,
                ],
            ),
        ]);
        assert_eq!(filtered.len(), 2);
        assert_eq!(*filtered[0].configuration(), id('a'));
        assert_eq!(filtered[0].capabilities(), [PanelCapability::Stop]);
        assert_eq!(*filtered[1].configuration(), id('c'));
        assert_eq!(
            filtered[1].capabilities(),
            [
                PanelCapability::Stop,
                PanelCapability::ClaudePermissionRequest
            ]
        );
    }

    #[test]
    fn merge_unites_the_same_key_and_skips_records_that_are_not_valid() {
        let explicit = [trust(id('a'), vec![PanelCapability::ClaudeWrite])];
        let merged = merge(
            &explicit,
            &[
                persisted(id('a'), PanelTrustValidity::Valid),
                persisted(id('b'), PanelTrustValidity::Valid),
                persisted(id('c'), PanelTrustValidity::NeedsReapproval),
                persisted(id('d'), PanelTrustValidity::Unreadable),
            ],
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(
            merged[0].capabilities(),
            [PanelCapability::Stop, PanelCapability::ClaudeWrite]
        );
        assert_eq!(*merged[1].configuration(), id('b'));
        assert_eq!(merged[1].capabilities(), [PanelCapability::Stop]);
    }
}
