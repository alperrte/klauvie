//! Klauvie's records while Klauvie does not run. Only the uninstaller needs them: it takes back
//! what Klauvie set up and, if the user says so, deletes the records themselves.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use klauvie_domain::ConfigurationId;
use klauvie_storage::{DeleteConsent, RuntimeLease, Storage, StorageError};

use crate::{Configuration, Scope, contract::encode_scope};

const PAGE: u32 = 200;

/// Holds the same lease as a running Klauvie, so the two never have the records at once.
pub struct StoppedRuntime {
    storage: Storage,
    _lease: RuntimeLease,
}

impl StoppedRuntime {
    /// Where the installed Klauvie keeps its records.
    #[cfg(windows)]
    pub fn default_directory() -> Result<PathBuf, StorageError> {
        RuntimeLease::default_directory()
    }

    /// Klauvie has its production data directory only on Windows so far.
    #[cfg(not(windows))]
    pub fn default_directory() -> Result<PathBuf, StorageError> {
        Err(StorageError::MissingLocalAppData)
    }

    /// `None` when Klauvie never stored anything, `Busy` while Klauvie is open.
    pub fn open(directory: &Path) -> Result<Option<Self>, StorageError> {
        if !directory.is_dir() {
            return Ok(None);
        }
        let lease = RuntimeLease::acquire(directory)?.ok_or(StorageError::Busy)?;
        let storage = Storage::open(directory)?;
        Ok(Some(Self {
            storage,
            _lease: lease,
        }))
    }

    /// Every project folder Klauvie heard of or has an approval for. Untrusted values.
    pub fn projects(&self) -> Result<BTreeSet<String>, StorageError> {
        let project = encode_scope(Scope::Project);
        let mut projects: BTreeSet<String> = self
            .storage
            .panel_trust()?
            .into_iter()
            .filter(|record| record.scope == project)
            .filter_map(|record| {
                let root = Path::new(&record.directory).parent()?;
                root.to_str().map(str::to_owned)
            })
            .collect();
        let mut after = None;
        loop {
            let page = self.storage.last_known_sessions(after, PAGE)?;
            let Some(last) = page.last() else {
                return Ok(projects);
            };
            after = Some(last.id);
            projects.extend(
                page.into_iter()
                    .filter_map(|saved| saved.session.metadata.workspace)
                    .map(|workspace| workspace.as_str().to_owned()),
            );
        }
    }

    /// Withdraws the approvals of these configurations. It can only take trust away.
    pub fn withdraw(&mut self, configurations: &[Configuration]) -> Result<(), StorageError> {
        self.storage.transaction(|write| {
            for configuration in configurations {
                if let Ok(id) = ConfigurationId::new(&configuration.wire_id()) {
                    write.delete_panel_trust(configuration.provider, &id)?;
                }
            }
            Ok(())
        })
    }

    /// Deletes the records, which the user must have agreed to. Files Klauvie did not make stay
    /// and are an error, and so is an open Klauvie.
    pub fn delete_records(directory: &Path, consent: DeleteConsent) -> Result<(), StorageError> {
        if directory.exists() {
            Storage::remove_data_directory(directory, consent)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use klauvie_domain::{
        AgentState, Provider, Session, SessionId, SessionKey, SessionLifecycle, SessionMetadata,
        WorkspaceId,
    };
    use klauvie_storage::PanelTrustRecord;

    use super::*;

    #[test]
    fn projects_come_from_sessions_and_approvals_and_approvals_can_be_withdrawn() {
        let root = tempfile::tempdir().unwrap();
        let provider = root.path().join("approved").join(".claude");
        std::fs::create_dir_all(&provider).unwrap();
        let configuration =
            Configuration::from_directory(Provider::Claude, Scope::Project, &provider).unwrap();
        let data = root.path().join("data");
        assert!(StoppedRuntime::open(&data).unwrap().is_none());

        let mut storage = Storage::open(&data).unwrap();
        let seen = PAGE as usize + 1;
        storage
            .transaction(|write| {
                for number in 0..seen {
                    write.save_session(&Session {
                        key: SessionKey {
                            provider: Provider::Claude,
                            session_id: SessionId::new(&format!("synthetic-{number}")).unwrap(),
                        },
                        metadata: SessionMetadata {
                            configuration: None,
                            workspace: Some(
                                WorkspaceId::new(&format!("C:/work/{number}")).unwrap(),
                            ),
                        },
                        lifecycle: SessionLifecycle::Observed,
                        state: AgentState::ReadyToReview,
                        last_activity: None,
                        last_seen_at: SystemTime::now(),
                        state_changed_at: None,
                        agents: Vec::new(),
                        tasks: Vec::new(),
                    })?;
                }
                write.upsert_panel_trust(&PanelTrustRecord {
                    provider: Provider::Claude,
                    configuration: ConfigurationId::new(&configuration.wire_id()).unwrap(),
                    scope: encode_scope(Scope::Project),
                    surface: 1,
                    capabilities: 1,
                    contract_version: 1,
                    approved_at: SystemTime::now(),
                    directory: "C:/approved/.claude".into(),
                })
            })
            .unwrap();
        drop(storage);

        let mut stopped = StoppedRuntime::open(&data).unwrap().unwrap();
        // An open Klauvie has the records to itself.
        assert!(matches!(
            StoppedRuntime::open(&data),
            Err(StorageError::Busy)
        ));
        let projects = stopped.projects().unwrap();
        assert_eq!(projects.len(), seen + 1);
        assert!(projects.contains("C:/approved") && projects.contains("C:/work/0"));

        stopped.withdraw(&[configuration]).unwrap();
        assert_eq!(stopped.projects().unwrap().len(), seen);
    }
}
