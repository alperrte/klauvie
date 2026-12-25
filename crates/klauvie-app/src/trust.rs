//! PanelTrust for the desktop: discovering configurations, live connection checks and the
//! conversions to the UI contract. Approval and revocation go through `RuntimeHost` only;
//! this crate never writes the trust table itself. Nothing here installs, repairs or changes
//! a hook: that is `setup`, after its own question to the user.

use std::{
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};

use klauvie_domain::{ConfigurationId, Provider};
use klauvie_integrations::{
    CAPABILITY_CONTRACT_VERSION, Configuration, ConnectionEvidence, ConnectionHealth, Discovery,
    DiscoveryInput, HealthCheck, HealthReport, HookState, LimitsPluginState, PanelCapability,
    PanelSurface, PanelTrustStatus, PanelTrustValidity, ReceiverHealth, RuntimeHost, Scope,
    StatusLineState, UnixMillis, discover, probe_receiver, production_allowed,
};

use crate::{
    AppError, InputField, TrustProblem,
    connection::{self, Approval, HookEvidence},
    dto::{
        AccountLimitsView, CapabilityOptionView, CapabilityView, ConfigurationRef,
        ConnectionHealthView, ConnectionStatusView, LimitSourceView, Millis, ProviderView,
        ScopeView, SurfaceView, TrustCandidateView, TrustRecordView, TrustValidityView, TrustView,
        UsageGap,
    },
    folder::local_directory,
    mapping::provider_view,
};

/// How long one connection check may run.
const CHECK_BUDGET: Duration = Duration::from_secs(5);
/// A verified check older than this must be repeated before approval.
pub const CHECK_VALIDITY: Duration = Duration::from_secs(10 * 60);
/// Project folders taken from session workspaces for discovery.
pub const MAX_PROJECTS: usize = 32;
/// The forwarder hooks call, installed next to the desktop executable.
const FORWARDER: &str = "klauvie-hook.exe";

const CAPABILITIES: [PanelCapability; 7] = [
    PanelCapability::Stop,
    PanelCapability::ClaudeWrite,
    PanelCapability::ClaudePermissionRequest,
    PanelCapability::ClaudeAskUserQuestion,
    PanelCapability::CodexRequestUserInput,
    PanelCapability::Subagents,
    PanelCapability::Interrupt,
];

struct Check {
    configuration: Configuration,
    check: HealthCheck,
    started: Instant,
    /// It started with the receipt of a real delivery, the only way it can end verified.
    with_evidence: bool,
}

/// Connection checks started from the trust screen, keyed by provider and configuration id.
#[derive(Default)]
pub struct TrustChecks {
    checks: HashMap<(Provider, String), Check>,
}

impl TrustChecks {
    /// Starts a check of one discovered configuration, replacing an earlier one. Reads the
    /// hook file and probes the local receiver; writes nothing.
    pub fn start(
        &mut self,
        host: &RuntimeHost,
        configuration: Configuration,
        discovered: &[Configuration],
    ) -> Result<(), AppError> {
        let evidence = host.panel_delivery(&configuration).and_then(|delivery| {
            ConnectionEvidence::from_confirmed_panel_delivery(&configuration, delivery).ok()
        });
        let with_evidence = evidence.is_some();
        let check = HealthCheck::start(
            configuration.clone(),
            forwarder(),
            configuration.overlapping(discovered),
            evidence,
            CHECK_BUDGET,
            probe_receiver,
        )
        .map_err(|_| AppError::Busy)?;
        self.checks.insert(
            (configuration.provider, configuration.wire_id()),
            Check {
                configuration,
                check,
                started: Instant::now(),
                with_evidence,
            },
        );
        Ok(())
    }

    fn status(&mut self, configuration: &Configuration) -> Option<HealthReport> {
        self.checks
            .get_mut(&(configuration.provider, configuration.wire_id()))
            .map(|check| check.check.poll())
    }

    /// A recent report that verifies exactly this configuration.
    pub fn verified(&mut self, configuration: &Configuration) -> Option<HealthReport> {
        let check = self
            .checks
            .get_mut(&(configuration.provider, configuration.wire_id()))?;
        let report = check.check.poll();
        (check.configuration == *configuration
            && check.started.elapsed() < CHECK_VALIDITY
            && report.verifies(configuration))
        .then_some(report)
    }

    /// Starts a silent check of every discovered configuration that is `due` one: a restart
    /// shows an approved connection again, and the first real delivery is noticed, without the
    /// user asking. Read-only like `start`; it approves nothing and never widens an approval.
    /// A refused start (too many checks) leaves that configuration as it was: the user can
    /// still check it by hand.
    pub fn verify_due(&mut self, host: &RuntimeHost, discovered: &[Configuration]) {
        let due: Vec<Configuration> = discovered
            .iter()
            .filter(|config| {
                let last = self
                    .checks
                    .get(&(config.provider, config.wire_id()))
                    .map(|check| LastCheck {
                        age: check.started.elapsed(),
                        with_evidence: check.with_evidence,
                    });
                due(
                    last,
                    approved(host.panel_trust_status(), config),
                    host.panel_delivery(config).is_some(),
                )
            })
            .cloned()
            .collect();
        for config in due {
            let _ = self.start(host, config, discovered);
        }
    }

    pub fn forget(&mut self, provider: Provider, configuration_id: &str) {
        self.checks.remove(&(provider, configuration_id.to_owned()));
    }
}

#[derive(Clone, Copy)]
struct LastCheck {
    age: Duration,
    with_evidence: bool,
}

/// Whether a configuration should be checked without the user asking. A recent check is
/// repeated only when it could not know about a delivery that has arrived since.
fn due(last: Option<LastCheck>, approved: bool, delivered: bool) -> bool {
    match last {
        Some(check) if check.age < CHECK_VALIDITY => delivered && !check.with_evidence,
        _ => approved || delivered,
    }
}

/// A valid stored approval of exactly this configuration.
fn approved(statuses: &[PanelTrustStatus], config: &Configuration) -> bool {
    statuses.iter().any(|status| {
        status.provider == config.provider
            && status.configuration.as_str() == config.wire_id()
            && status.validity == PanelTrustValidity::Valid
    })
}

/// Project folders of stored project approvals, so a restart finds them again before a
/// session of that project is in view. The stored directory is the provider folder inside
/// the project; its parent is the project.
pub fn approved_projects(statuses: &[PanelTrustStatus]) -> Vec<String> {
    statuses
        .iter()
        .filter(|status| status.scope == Some(Scope::Project))
        .filter_map(|status| {
            std::path::Path::new(&status.directory)
                .parent()
                .and_then(|root| root.to_str())
                .map(str::to_owned)
        })
        .collect()
}

pub fn forwarder() -> PathBuf {
    std::env::current_exe()
        .map(|exe| exe.with_file_name(FORWARDER))
        .unwrap_or_else(|_| PathBuf::from(FORWARDER))
}

/// Provider configurations on this computer: the user's own and those of the given session
/// workspaces. Workspace values are untrusted, so only local directories are looked into.
pub fn discover_configurations<'a>(workspaces: impl Iterator<Item = &'a str>) -> Discovery {
    let mut projects: Vec<PathBuf> = Vec::new();
    for workspace in workspaces {
        if projects.len() >= MAX_PROJECTS {
            break;
        }
        if let Ok(directory) = local_directory(workspace) {
            let path = directory.path().to_path_buf();
            if !projects.contains(&path) {
                projects.push(path);
            }
        }
    }
    discover(&DiscoveryInput {
        home: user_home(),
        claude_config_dir: env_dir("CLAUDE_CONFIG_DIR"),
        codex_home: env_dir("CODEX_HOME"),
        explicit: Vec::new(),
        projects,
    })
}

pub fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

pub fn user_home() -> Option<PathBuf> {
    env_dir("USERPROFILE").or_else(|| env_dir("HOME"))
}

/// A configuration id from the UI: the 64-character lowercase hex `wire_id`.
pub fn configuration_id(reference: &ConfigurationRef) -> Result<(Provider, String), AppError> {
    let id = &reference.configuration_id;
    let valid = id.len() == 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if !valid {
        return Err(AppError::InvalidInput {
            field: InputField::Configuration,
        });
    }
    Ok((provider(reference.provider), id.clone()))
}

/// The discovered configuration with this identity, never a path from the UI.
pub fn find(
    discovered: &[Configuration],
    provider: Provider,
    id: &str,
) -> Result<Configuration, AppError> {
    discovered
        .iter()
        .find(|config| config.provider == provider && config.wire_id() == id)
        .cloned()
        .ok_or(AppError::Trust {
            reason: TrustProblem::ConfigurationNotFound,
        })
}

pub fn stored_id(id: &str) -> Result<ConfigurationId, AppError> {
    ConfigurationId::new(id).map_err(|_| AppError::InvalidInput {
        field: InputField::Configuration,
    })
}

pub fn view(
    statuses: &[PanelTrustStatus],
    discovered: &Discovery,
    checks: &mut TrustChecks,
    claude_limits: AccountLimitsView,
    load_failed: bool,
) -> Result<TrustView, AppError> {
    let forwarder = forwarder();
    let configurations = &discovered.configurations;
    let mut hooks = HashMap::new();
    let candidates = configurations
        .iter()
        .map(|config| {
            let id = config.wire_id();
            let report = checks.status(config);
            let stored = statuses.iter().find(|status| {
                status.provider == config.provider && status.configuration.as_str() == id
            });
            let hook = HookEvidence::of(report, || {
                HookState::read(config, &forwarder, &config.overlapping(configurations))
            });
            hooks.insert((config.provider, id.clone()), hook);
            TrustCandidateView {
                provider: provider_view(config.provider),
                trusted: stored.is_some(),
                status: connection::status(Approval::of(stored), hook),
                live_verified: hook == HookEvidence::Live,
                configuration_id: id,
                scope: scope_view(config.scope),
                directory: shown_directory(&config.directory.display().to_string()),
                health: report.map_or(ConnectionHealthView::NotChecked, |report| {
                    health_view(report.status)
                }),
                provider_review_may_be_required: report
                    .is_some_and(|report| report.provider_review_may_be_required),
                receiver_authenticated: report
                    .is_some_and(|report| report.receiver == ReceiverHealth::Authenticated),
                time_limit_outdated: report.is_some_and(|report| report.time_limit_outdated),
                capabilities: options(config.provider),
                status_line: StatusLineState::read(config, &forwarder).map(status_line_view),
                limits_plugin: LimitsPluginState::read(config, &forwarder).map(limits_plugin_view),
            }
        })
        .collect();
    let records = statuses
        .iter()
        .map(|status| {
            let found = hooks.get(&(status.provider, status.configuration.as_str().to_owned()));
            let hook = found.copied().unwrap_or_else(|| {
                if discovered.unreadable.contains(&status.provider) {
                    HookEvidence::Unclear
                } else {
                    HookEvidence::Absent
                }
            });
            record_view(status, connection::status(Approval::of(Some(status)), hook))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(TrustView {
        contract_version: CAPABILITY_CONTRACT_VERSION,
        records,
        candidates,
        unreadable: discovered
            .unreadable
            .iter()
            .copied()
            .map(provider_view)
            .collect(),
        claude_limits,
        load_failed,
    })
}

/// The capabilities that apply to a provider and whether the contract allows each one.
fn options(provider: Provider) -> Vec<CapabilityOptionView> {
    CAPABILITIES
        .into_iter()
        .filter(|capability| match capability {
            PanelCapability::Stop | PanelCapability::Subagents | PanelCapability::Interrupt => true,
            PanelCapability::ClaudeWrite
            | PanelCapability::ClaudePermissionRequest
            | PanelCapability::ClaudeAskUserQuestion => provider == Provider::Claude,
            PanelCapability::CodexRequestUserInput => provider == Provider::Codex,
            // Never offered: the contract keeps Codex `PermissionRequest` closed.
            PanelCapability::CodexPermissionRequest => false,
        })
        // A capability the contract allows on no surface is not offered at all: it opens only
        // with a new contract version, after a live test.
        .filter(|capability| {
            [PanelSurface::VsCodePanel, PanelSurface::Cli]
                .into_iter()
                .any(|surface| production_allowed(provider, surface, *capability))
        })
        .filter_map(|capability| {
            Some(CapabilityOptionView {
                capability: capability_view(capability)?,
                vs_code_panel: production_allowed(provider, PanelSurface::VsCodePanel, capability),
                cli: production_allowed(provider, PanelSurface::Cli, capability),
            })
        })
        .collect()
}

fn record_view(
    status: &PanelTrustStatus,
    connection: ConnectionStatusView,
) -> Result<TrustRecordView, AppError> {
    let capabilities =
        |list: &[PanelCapability]| list.iter().copied().filter_map(capability_view).collect();
    Ok(TrustRecordView {
        provider: provider_view(status.provider),
        configuration_id: status.configuration.as_str().to_owned(),
        scope: status.scope.map(scope_view),
        surface: status.surface.map(|surface| match surface {
            PanelSurface::VsCodePanel => SurfaceView::VsCodePanel,
            PanelSurface::Cli => SurfaceView::Cli,
        }),
        directory: shown_directory(&status.directory),
        approved_at: Millis::new(UnixMillis::try_from(status.approved_at)?.0)?,
        contract_version: status.contract_version,
        validity: match status.validity {
            PanelTrustValidity::Valid => TrustValidityView::Valid,
            PanelTrustValidity::NeedsReapproval => TrustValidityView::NeedsReapproval,
            PanelTrustValidity::Unreadable => TrustValidityView::Unreadable,
        },
        status: connection,
        selected: capabilities(&status.selected),
        active: capabilities(&status.active),
        withdrawn: capabilities(&status.withdrawn_by_contract),
    })
}

/// The directory as the user knows it. Discovery stores canonical Windows paths, which carry
/// the `\\?\` verbatim prefix; it is display noise, so a local path loses it and a share
/// goes back to `\\server\share`. Text only: identity is the configuration id.
pub fn shown_directory(directory: &str) -> String {
    if let Some(share) = directory.strip_prefix("\\\\?\\UNC\\") {
        return format!("\\\\{share}");
    }
    directory
        .strip_prefix("\\\\?\\")
        .unwrap_or(directory)
        .to_owned()
}

fn health_view(health: ConnectionHealth) -> ConnectionHealthView {
    match health {
        ConnectionHealth::Checking => ConnectionHealthView::Checking,
        ConnectionHealth::Configured => ConnectionHealthView::Configured,
        ConnectionHealth::Verified => ConnectionHealthView::Verified,
        ConnectionHealth::NeedsRepair => ConnectionHealthView::NeedsRepair,
        ConnectionHealth::Unknown => ConnectionHealthView::Unknown,
        ConnectionHealth::Disconnected => ConnectionHealthView::Disconnected,
    }
}

/// What Claude's missing plan limits wait for, given the sources these configurations have.
pub fn limits_gap(discovered: &[Configuration]) -> UsageGap {
    let forwarder = forwarder();
    let any = |sends: &dyn Fn(&Configuration) -> bool| discovered.iter().any(sends);
    if any(&|config| {
        matches!(
            LimitsPluginState::read(config, &forwarder),
            Some(LimitsPluginState::Installed | LimitsPluginState::Outdated { .. })
        )
    }) {
        UsageGap::Waiting
    } else if any(&|config| {
        matches!(
            StatusLineState::read(config, &forwarder),
            Some(StatusLineState::Installed { .. } | StatusLineState::Outdated)
        )
    }) {
        UsageGap::WaitingTerminal
    } else {
        UsageGap::NotConnected
    }
}

fn status_line_view(state: StatusLineState) -> LimitSourceView {
    match state {
        StatusLineState::NotInstalled { .. } => LimitSourceView::NotInstalled,
        StatusLineState::Installed { .. } => LimitSourceView::Installed,
        StatusLineState::Outdated => LimitSourceView::Outdated,
        StatusLineState::Unreadable => LimitSourceView::Unreadable,
    }
}

fn limits_plugin_view(state: LimitsPluginState) -> LimitSourceView {
    match state {
        LimitsPluginState::NotInstalled => LimitSourceView::NotInstalled,
        LimitsPluginState::Installed => LimitSourceView::Installed,
        LimitsPluginState::Outdated { .. } => LimitSourceView::Outdated,
        LimitsPluginState::Unreadable => LimitSourceView::Unreadable,
    }
}

pub fn scope_view(scope: Scope) -> ScopeView {
    match scope {
        Scope::User => ScopeView::User,
        Scope::Project => ScopeView::Project,
    }
}

pub fn provider(provider: ProviderView) -> Provider {
    match provider {
        ProviderView::Claude => Provider::Claude,
        ProviderView::Codex => Provider::Codex,
    }
}

pub fn surface(surface: SurfaceView) -> PanelSurface {
    match surface {
        SurfaceView::VsCodePanel => PanelSurface::VsCodePanel,
        SurfaceView::Cli => PanelSurface::Cli,
    }
}

pub fn capability(capability: CapabilityView) -> PanelCapability {
    match capability {
        CapabilityView::Stop => PanelCapability::Stop,
        CapabilityView::ClaudeWrite => PanelCapability::ClaudeWrite,
        CapabilityView::ClaudePermissionRequest => PanelCapability::ClaudePermissionRequest,
        CapabilityView::ClaudeAskUserQuestion => PanelCapability::ClaudeAskUserQuestion,
        CapabilityView::CodexRequestUserInput => PanelCapability::CodexRequestUserInput,
        CapabilityView::Subagents => PanelCapability::Subagents,
        CapabilityView::Interrupt => PanelCapability::Interrupt,
    }
}

/// None for the Codex P1 capabilities: the contract allows none, so the UI never shows them.
fn capability_view(capability: PanelCapability) -> Option<CapabilityView> {
    Some(match capability {
        PanelCapability::Stop => CapabilityView::Stop,
        PanelCapability::ClaudeWrite => CapabilityView::ClaudeWrite,
        PanelCapability::ClaudePermissionRequest => CapabilityView::ClaudePermissionRequest,
        PanelCapability::ClaudeAskUserQuestion => CapabilityView::ClaudeAskUserQuestion,
        PanelCapability::CodexRequestUserInput => CapabilityView::CodexRequestUserInput,
        PanelCapability::Subagents => CapabilityView::Subagents,
        PanelCapability::Interrupt => CapabilityView::Interrupt,
        PanelCapability::CodexPermissionRequest => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codex offers everything but `PermissionRequest`, which stays closed.
    #[test]
    fn codex_offers_every_signal_but_never_permission_requests() {
        let codex: Vec<_> = options(Provider::Codex)
            .into_iter()
            .map(|option| (option.capability, option.vs_code_panel, option.cli))
            .collect();
        assert_eq!(
            codex,
            [
                (CapabilityView::Stop, true, false),
                (CapabilityView::CodexRequestUserInput, true, false),
                (CapabilityView::Subagents, true, false),
                (CapabilityView::Interrupt, true, false),
            ]
        );
        let claude = options(Provider::Claude);
        assert!(
            claude
                .iter()
                .all(|option| option.capability != CapabilityView::CodexRequestUserInput)
        );
    }

    fn status(
        scope: Option<Scope>,
        directory: &str,
        validity: PanelTrustValidity,
    ) -> PanelTrustStatus {
        PanelTrustStatus {
            provider: Provider::Claude,
            configuration: ConfigurationId::new(&"a".repeat(64)).unwrap(),
            scope,
            surface: Some(PanelSurface::VsCodePanel),
            directory: directory.into(),
            approved_at: std::time::SystemTime::UNIX_EPOCH,
            contract_version: CAPABILITY_CONTRACT_VERSION,
            validity,
            selected: vec![PanelCapability::Stop],
            active: vec![PanelCapability::Stop],
            withdrawn_by_contract: Vec::new(),
        }
    }

    /// A restart rediscovers approved project folders; user-scope approvals need no folder.
    #[test]
    fn approved_projects_are_the_parents_of_project_approvals_only() {
        // Stored directories are paths of the computer Klauvie runs on.
        let (project, directory) = if cfg!(windows) {
            (r"C:\work\app", r"C:\work\app\.claude")
        } else {
            ("/work/app", "/work/app/.claude")
        };
        let statuses = [
            status(Some(Scope::Project), directory, PanelTrustValidity::Valid),
            status(
                Some(Scope::User),
                r"C:\Users\me\.claude",
                PanelTrustValidity::Valid,
            ),
            status(None, r"C:\odd\.claude", PanelTrustValidity::Unreadable),
        ];
        assert_eq!(approved_projects(&statuses), [project]);
    }

    /// Only a valid approval of this exact configuration starts a silent re-check.
    #[test]
    fn silent_recheck_needs_a_valid_approval_of_the_same_configuration() {
        let dir = std::env::temp_dir().join("klauvie-trust-approved");
        std::fs::create_dir_all(&dir).unwrap();
        let config = Configuration::from_directory(Provider::Claude, Scope::User, &dir).unwrap();
        let mut valid = status(Some(Scope::User), "x", PanelTrustValidity::Valid);
        valid.configuration = ConfigurationId::new(&config.wire_id()).unwrap();
        assert!(approved(std::slice::from_ref(&valid), &config));
        let mut stale = valid.clone();
        stale.validity = PanelTrustValidity::NeedsReapproval;
        assert!(!approved(&[stale], &config));
        let other = status(Some(Scope::User), "x", PanelTrustValidity::Valid);
        assert!(!approved(&[other], &config));
        let mut codex = valid;
        codex.provider = Provider::Codex;
        assert!(!approved(&[codex], &config));
    }

    #[test]
    fn a_delivery_is_checked_once_and_nothing_is_checked_without_a_reason() {
        let last = |age, with_evidence| Some(LastCheck { age, with_evidence });
        let recent = Duration::from_secs(1);

        assert!(!due(None, false, false));
        assert!(due(None, true, false));
        assert!(due(None, false, true));

        // The check ran before the first delivery, so it could not see it.
        assert!(due(last(recent, false), false, true));
        assert!(!due(last(recent, true), false, true));
        assert!(!due(last(recent, false), true, false));

        // An approval needs a fresh report.
        assert!(due(last(CHECK_VALIDITY, true), false, true));
        assert!(!due(last(CHECK_VALIDITY, false), false, false));
    }

    fn reference(id: &str) -> ConfigurationRef {
        ConfigurationRef {
            provider: ProviderView::Claude,
            configuration_id: id.into(),
        }
    }

    #[test]
    fn configuration_ids_must_be_lowercase_hex_wire_ids() {
        assert!(configuration_id(&reference(&"a1".repeat(32))).is_ok());
        for id in [
            "",
            "abc",
            &"A".repeat(64),
            &"g".repeat(64),
            &"a".repeat(65),
            &format!("{} ", "a".repeat(63)),
        ] {
            assert_eq!(
                configuration_id(&reference(id)),
                Err(AppError::InvalidInput {
                    field: InputField::Configuration
                }),
                "{id:?}"
            );
        }
    }

    #[test]
    fn options_follow_the_capability_contract() {
        let claude = options(Provider::Claude);
        assert_eq!(claude.len(), 6);
        assert_eq!(claude[4].capability, CapabilityView::Subagents);
        assert_eq!(claude[5].capability, CapabilityView::Interrupt);
        assert!(
            claude
                .iter()
                .all(|option| option.vs_code_panel && !option.cli)
        );
        let codex = options(Provider::Codex);
        let shown: Vec<_> = codex.iter().map(|option| option.capability).collect();
        assert_eq!(
            shown,
            [
                CapabilityView::Stop,
                CapabilityView::CodexRequestUserInput,
                CapabilityView::Subagents,
                CapabilityView::Interrupt
            ]
        );
        assert!(
            codex
                .iter()
                .all(|option| option.vs_code_panel && !option.cli)
        );
    }

    #[test]
    fn directories_are_shown_without_the_verbatim_prefix() {
        assert_eq!(
            shown_directory(r"\\?\C:\Users\dev\.claude"),
            r"C:\Users\dev\.claude"
        );
        assert_eq!(
            shown_directory(r"\\?\UNC\server\share\.codex"),
            r"\\server\share\.codex"
        );
        assert_eq!(shown_directory(r"C:\work\.claude"), r"C:\work\.claude");
        assert_eq!(shown_directory("/home/dev/.claude"), "/home/dev/.claude");
    }

    /// Criterion: a missing hook or folder is a connection problem even when the approval has
    /// also lapsed, and a folder that cannot be read is never called missing.
    #[test]
    fn a_record_reports_the_connection_before_the_approval() {
        let shown = |validity, unreadable: &[Provider]| {
            let discovered = Discovery {
                configurations: Vec::new(),
                unreadable: unreadable.iter().copied().collect(),
            };
            let view = view(
                &[status(Some(Scope::User), "x", validity)],
                &discovered,
                &mut TrustChecks::default(),
                AccountLimitsView::Unavailable,
                false,
            )
            .unwrap();
            view.records[0].status
        };
        for validity in [
            PanelTrustValidity::Valid,
            PanelTrustValidity::NeedsReapproval,
        ] {
            assert_eq!(shown(validity, &[]), ConnectionStatusView::Problem);
            assert_eq!(
                shown(validity, &[Provider::Codex]),
                ConnectionStatusView::Problem
            );
            assert_eq!(
                shown(validity, &[Provider::Claude]),
                ConnectionStatusView::Undetermined
            );
        }
    }

    #[test]
    fn an_unchecked_configuration_is_judged_by_its_hook_file() {
        let dir = tempfile::tempdir().unwrap();
        let config =
            Configuration::from_directory(Provider::Claude, Scope::User, dir.path()).unwrap();
        let discovered = Discovery {
            configurations: vec![config.clone()],
            unreadable: Default::default(),
        };
        let mut approval = status(Some(Scope::User), "x", PanelTrustValidity::NeedsReapproval);
        approval.configuration = ConfigurationId::new(&config.wire_id()).unwrap();
        let shown = |statuses: &[PanelTrustStatus]| {
            let view = view(
                statuses,
                &discovered,
                &mut TrustChecks::default(),
                AccountLimitsView::Unavailable,
                false,
            )
            .unwrap();
            assert!(!view.candidates[0].live_verified);
            for record in &view.records {
                assert_eq!(record.status, view.candidates[0].status);
            }
            view.candidates[0].status
        };
        assert_eq!(shown(&[]), ConnectionStatusView::NotInstalled);
        assert_eq!(shown(&[approval]), ConnectionStatusView::Problem);
        std::fs::write(config.hooks_path(), "{ not json").unwrap();
        assert_eq!(shown(&[]), ConnectionStatusView::Problem);
    }

    #[test]
    fn an_unknown_configuration_is_not_found() {
        assert_eq!(
            find(&[], Provider::Claude, &"a".repeat(64)),
            Err(AppError::Trust {
                reason: TrustProblem::ConfigurationNotFound
            })
        );
    }
}
