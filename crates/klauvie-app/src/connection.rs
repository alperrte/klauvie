//! The one connection status the user sees, made from three facts that stay separate: the
//! user's stored approval, the hook file and the live check. Pure, so every combination is
//! tested here and no screen needs a rule of its own (ONBOARDING.md "Connection status").

use klauvie_integrations::{
    ConnectionHealth, HealthReport, HookState, PanelTrustStatus, PanelTrustValidity, ReceiverHealth,
};

use crate::dto::ConnectionStatusView;

/// The user's stored approval of one configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    None,
    /// Valid, and at least one approved event is still allowed by the contract.
    Active,
    /// Stored, but it monitors nothing until the user approves again.
    Lapsed,
}

impl Approval {
    pub fn of(stored: Option<&PanelTrustStatus>) -> Self {
        match stored {
            None => Self::None,
            Some(status)
                if status.validity == PanelTrustValidity::Valid && !status.active.is_empty() =>
            {
                Self::Active
            }
            Some(_) => Self::Lapsed,
        }
    }
}

/// What is known about the hook of one configuration right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvidence {
    Checking,
    /// The file or folder could not be read, or the check gave no clear answer.
    Unclear,
    Absent,
    Broken,
    /// In place, but nothing asked Klauvie's receiver yet in this run.
    Unchecked,
    /// In place, but Klauvie's receiver does not answer.
    Unreachable,
    /// In place and the receiver answers. No real activity was seen in this run.
    Reachable,
    /// A real session delivered an event through exactly this hook in this run.
    Live,
}

impl HookEvidence {
    /// `hook` reads the file and is asked only when no check has run.
    pub fn of(report: Option<HealthReport>, hook: impl FnOnce() -> HookState) -> Self {
        if let Some(report) = report {
            return Self::checked(report.status, report.receiver);
        }
        match hook() {
            HookState::Absent => Self::Absent,
            HookState::Installed { .. } => Self::Unchecked,
            HookState::Broken => Self::Broken,
            HookState::Unreadable => Self::Unclear,
        }
    }

    fn checked(health: ConnectionHealth, receiver: ReceiverHealth) -> Self {
        match (health, receiver) {
            (ConnectionHealth::Checking, _) => Self::Checking,
            (ConnectionHealth::Unknown, _) => Self::Unclear,
            (ConnectionHealth::Disconnected, _) => Self::Absent,
            (ConnectionHealth::NeedsRepair, _) => Self::Broken,
            (ConnectionHealth::Verified, _) => Self::Live,
            (ConnectionHealth::Configured, ReceiverHealth::Authenticated) => Self::Reachable,
            (ConnectionHealth::Configured, ReceiverHealth::Offline) => Self::Unreachable,
            (ConnectionHealth::Configured, ReceiverHealth::Unknown) => Self::Unclear,
        }
    }
}

/// A real connection problem always wins over an approval that needs renewing: approving again
/// would not repair it. Only `Active` with an answering receiver is ever connected.
pub fn status(approval: Approval, hook: HookEvidence) -> ConnectionStatusView {
    match (hook, approval) {
        (HookEvidence::Checking, _) | (HookEvidence::Unchecked, Approval::Active) => {
            ConnectionStatusView::Checking
        }
        (HookEvidence::Unclear, _) | (HookEvidence::Unchecked, Approval::None) => {
            ConnectionStatusView::Undetermined
        }
        (HookEvidence::Absent, Approval::None) => ConnectionStatusView::NotInstalled,
        (HookEvidence::Absent | HookEvidence::Broken | HookEvidence::Unreachable, _) => {
            ConnectionStatusView::Problem
        }
        (HookEvidence::Reachable | HookEvidence::Live, Approval::Active) => {
            ConnectionStatusView::Connected
        }
        (HookEvidence::Reachable, Approval::None) => ConnectionStatusView::WaitingForActivity,
        (HookEvidence::Live, Approval::None)
        | (
            HookEvidence::Unchecked | HookEvidence::Reachable | HookEvidence::Live,
            Approval::Lapsed,
        ) => ConnectionStatusView::ApprovalNeeded,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klauvie_domain::{ConfigurationId, Provider};
    use klauvie_integrations::{PanelCapability, PanelSurface};

    /// Every combination, so a new state or a changed priority has to be decided here.
    #[test]
    fn every_combination_has_one_status() {
        use ConnectionStatusView as View;
        for (hook, none, active, lapsed) in [
            (
                HookEvidence::Checking,
                View::Checking,
                View::Checking,
                View::Checking,
            ),
            (
                HookEvidence::Unclear,
                View::Undetermined,
                View::Undetermined,
                View::Undetermined,
            ),
            (
                HookEvidence::Absent,
                View::NotInstalled,
                View::Problem,
                View::Problem,
            ),
            (
                HookEvidence::Broken,
                View::Problem,
                View::Problem,
                View::Problem,
            ),
            (
                HookEvidence::Unchecked,
                View::Undetermined,
                View::Checking,
                View::ApprovalNeeded,
            ),
            (
                HookEvidence::Unreachable,
                View::Problem,
                View::Problem,
                View::Problem,
            ),
            (
                HookEvidence::Reachable,
                View::WaitingForActivity,
                View::Connected,
                View::ApprovalNeeded,
            ),
            (
                HookEvidence::Live,
                View::ApprovalNeeded,
                View::Connected,
                View::ApprovalNeeded,
            ),
        ] {
            assert_eq!(status(Approval::None, hook), none, "{hook:?}, no approval");
            assert_eq!(status(Approval::Active, hook), active, "{hook:?}, active");
            assert_eq!(status(Approval::Lapsed, hook), lapsed, "{hook:?}, lapsed");
        }
    }

    #[test]
    fn only_an_absent_hook_without_approval_reads_as_not_installed() {
        for state in [
            HookState::Installed {
                time_limit_outdated: false,
            },
            HookState::Broken,
            HookState::Unreadable,
        ] {
            assert_ne!(
                status(Approval::None, HookEvidence::of(None, || state)),
                ConnectionStatusView::NotInstalled,
                "{state:?}"
            );
        }
        assert_eq!(
            status(Approval::None, HookEvidence::of(None, || HookState::Absent)),
            ConnectionStatusView::NotInstalled
        );
    }

    /// The receiver's answer says nothing about a hook that is missing, broken or unreadable.
    #[test]
    fn an_answering_receiver_never_hides_a_hook_problem() {
        use ConnectionHealth as Health;
        use ReceiverHealth as Receiver;
        for receiver in [
            Receiver::Authenticated,
            Receiver::Offline,
            Receiver::Unknown,
        ] {
            for (health, evidence) in [
                (Health::Checking, HookEvidence::Checking),
                (Health::Unknown, HookEvidence::Unclear),
                (Health::Disconnected, HookEvidence::Absent),
                (Health::NeedsRepair, HookEvidence::Broken),
            ] {
                assert_eq!(HookEvidence::checked(health, receiver), evidence);
            }
        }
        for (receiver, evidence) in [
            (Receiver::Authenticated, HookEvidence::Reachable),
            (Receiver::Offline, HookEvidence::Unreachable),
            (Receiver::Unknown, HookEvidence::Unclear),
        ] {
            assert_eq!(
                HookEvidence::checked(Health::Configured, receiver),
                evidence
            );
        }
        assert_eq!(
            HookEvidence::checked(Health::Verified, Receiver::Authenticated),
            HookEvidence::Live
        );
    }

    fn stored(validity: PanelTrustValidity, active: Vec<PanelCapability>) -> PanelTrustStatus {
        PanelTrustStatus {
            provider: Provider::Claude,
            configuration: ConfigurationId::new(&"a".repeat(64)).unwrap(),
            scope: None,
            surface: Some(PanelSurface::VsCodePanel),
            directory: String::new(),
            approved_at: std::time::SystemTime::UNIX_EPOCH,
            contract_version: 1,
            validity,
            selected: vec![PanelCapability::Stop],
            active,
            withdrawn_by_contract: Vec::new(),
        }
    }

    #[test]
    fn an_approval_counts_only_while_it_monitors_something() {
        let stop = || vec![PanelCapability::Stop];
        assert_eq!(Approval::of(None), Approval::None);
        assert_eq!(
            Approval::of(Some(&stored(PanelTrustValidity::Valid, stop()))),
            Approval::Active
        );
        for lapsed in [
            stored(PanelTrustValidity::Valid, Vec::new()),
            stored(PanelTrustValidity::NeedsReapproval, stop()),
            stored(PanelTrustValidity::Unreadable, stop()),
        ] {
            assert_eq!(Approval::of(Some(&lapsed)), Approval::Lapsed);
        }
    }
}
