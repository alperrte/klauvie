use std::time::SystemTime;

use klauvie_domain::{ConfigurationId, Provider};
use rusqlite::{Connection, params};

use crate::{
    Result, Storage, StorageError, WriteTransaction,
    values::{decode_provider, from_utc, provider, required_id, to_utc},
};

/// Upper bound on stored approvals. One per discovered configuration is expected.
pub const MAX_PANEL_TRUST: usize = 64;
const MAX_DIRECTORY_BYTES: usize = 32_767;

/// The user's approval of one hook configuration. Integrations owns the meaning of
/// `scope`, `surface` and the `capabilities` bits; storage bounds them and keeps them intact.
/// Only identity, directory and capability metadata is stored, never content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelTrustRecord {
    pub provider: Provider,
    pub configuration: ConfigurationId,
    /// 1 = user, 2 = project.
    pub scope: u8,
    /// 1 = VS Code panel, 2 = CLI. The user's declaration, not evidence.
    pub surface: u8,
    /// Non-zero bit set of selected capabilities.
    pub capabilities: u16,
    pub contract_version: u16,
    pub approved_at: SystemTime,
    pub directory: String,
}

impl Storage {
    /// All stored approvals in key order. A damaged row fails the whole read.
    pub fn panel_trust(&self) -> Result<Vec<PanelTrustRecord>> {
        read(&self.connection)
    }
}

impl WriteTransaction<'_> {
    /// Insert or replace the approval for the record's `(provider, configuration)`.
    pub fn upsert_panel_trust(&self, record: &PanelTrustRecord) -> Result<()> {
        validate(record)?;
        let exists: bool = self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM panel_trust WHERE provider = ?1 AND configuration_id = ?2)",
            params![provider(record.provider), record.configuration.as_str()],
            |row| row.get(0),
        )?;
        let stored: i64 =
            self.connection
                .query_row("SELECT count(*) FROM panel_trust", [], |row| row.get(0))?;
        if !exists && stored >= MAX_PANEL_TRUST as i64 {
            return Err(StorageError::InvalidInput("panel trust limit"));
        }
        self.connection.execute(
            "INSERT INTO panel_trust (provider, configuration_id, scope, surface, capabilities,
                 contract_version, approved_utc, directory)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (provider, configuration_id) DO UPDATE SET
                 scope = excluded.scope, surface = excluded.surface,
                 capabilities = excluded.capabilities, contract_version = excluded.contract_version,
                 approved_utc = excluded.approved_utc, directory = excluded.directory",
            params![
                provider(record.provider),
                record.configuration.as_str(),
                record.scope,
                record.surface,
                record.capabilities,
                record.contract_version,
                to_utc(record.approved_at)?,
                record.directory,
            ],
        )?;
        Ok(())
    }

    /// Returns false when no approval was stored for the key.
    pub fn delete_panel_trust(
        &self,
        provider_value: Provider,
        configuration: &ConfigurationId,
    ) -> Result<bool> {
        Ok(self.connection.execute(
            "DELETE FROM panel_trust WHERE provider = ?1 AND configuration_id = ?2",
            params![provider(provider_value), configuration.as_str()],
        )? == 1)
    }

    pub fn panel_trust(&self) -> Result<Vec<PanelTrustRecord>> {
        read(self.connection)
    }
}

fn validate(record: &PanelTrustRecord) -> Result<()> {
    let id = record.configuration.as_str();
    if id.len() != 64 || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(StorageError::InvalidInput("configuration id"));
    }
    if !matches!(record.scope, 1 | 2) || !matches!(record.surface, 1 | 2) {
        return Err(StorageError::InvalidInput("trust scope or surface"));
    }
    if record.capabilities == 0 || record.contract_version == 0 {
        return Err(StorageError::InvalidInput("trust capabilities or contract"));
    }
    if record.directory.is_empty() || record.directory.len() > MAX_DIRECTORY_BYTES {
        return Err(StorageError::InvalidInput("trust directory"));
    }
    Ok(())
}

fn read(connection: &Connection) -> Result<Vec<PanelTrustRecord>> {
    let mut statement = connection.prepare(
        "SELECT provider, configuration_id, scope, surface, capabilities, contract_version,
                approved_utc, directory
         FROM panel_trust ORDER BY provider, configuration_id LIMIT ?1",
    )?;
    let mut rows = statement.query([MAX_PANEL_TRUST as i64 + 1])?;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        if records.len() == MAX_PANEL_TRUST {
            return Err(StorageError::InvalidSchema);
        }
        let narrow = |index| -> Result<u16> {
            u16::try_from(row.get::<_, i64>(index)?).map_err(|_| StorageError::InvalidSchema)
        };
        records.push(PanelTrustRecord {
            provider: decode_provider(row.get(0)?)?,
            configuration: required_id(row, 1, ConfigurationId::new)?,
            scope: u8::try_from(narrow(2)?).map_err(|_| StorageError::InvalidSchema)?,
            surface: u8::try_from(narrow(3)?).map_err(|_| StorageError::InvalidSchema)?,
            capabilities: narrow(4)?,
            contract_version: narrow(5)?,
            approved_at: from_utc(row.get(6)?)?,
            directory: row.get(7)?,
        });
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    fn record(seed: u8) -> PanelTrustRecord {
        PanelTrustRecord {
            provider: if seed.is_multiple_of(2) {
                Provider::Claude
            } else {
                Provider::Codex
            },
            configuration: ConfigurationId::new(&format!("{seed:064x}")).unwrap(),
            scope: 1,
            surface: 1,
            capabilities: 1,
            contract_version: 1,
            approved_at: UNIX_EPOCH + Duration::from_micros(1_700_000_000_000_000),
            directory: format!("C:\\fixture\\config-{seed}"),
        }
    }

    #[test]
    fn approvals_round_trip_replace_delete_and_survive_reopen() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("private");
        let mut storage = Storage::open(&directory).unwrap();
        let (first, second) = (record(2), record(3));
        storage
            .transaction(|tx| {
                tx.upsert_panel_trust(&first)?;
                tx.upsert_panel_trust(&second)
            })
            .unwrap();
        assert_eq!(
            storage.panel_trust().unwrap(),
            [first.clone(), second.clone()]
        );

        let replaced = PanelTrustRecord {
            capabilities: 0b1111,
            surface: 2,
            ..first.clone()
        };
        storage
            .transaction(|tx| tx.upsert_panel_trust(&replaced))
            .unwrap();
        drop(storage);
        let mut storage = Storage::open(&directory).unwrap();
        assert_eq!(storage.panel_trust().unwrap(), [replaced, second.clone()]);

        let removed = storage
            .transaction(|tx| {
                Ok((
                    tx.delete_panel_trust(first.provider, &first.configuration)?,
                    tx.delete_panel_trust(first.provider, &first.configuration)?,
                ))
            })
            .unwrap();
        assert_eq!(removed, (true, false));
        assert_eq!(storage.panel_trust().unwrap(), [second]);
    }

    #[test]
    fn invalid_approvals_are_rejected_without_writing() {
        let root = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(root.path().join("private")).unwrap();
        let invalid = [
            PanelTrustRecord {
                configuration: ConfigurationId::new("not-a-wire-id").unwrap(),
                ..record(2)
            },
            PanelTrustRecord {
                configuration: ConfigurationId::new(&"A".repeat(64)).unwrap(),
                ..record(2)
            },
            PanelTrustRecord {
                scope: 3,
                ..record(2)
            },
            PanelTrustRecord {
                surface: 0,
                ..record(2)
            },
            PanelTrustRecord {
                capabilities: 0,
                ..record(2)
            },
            PanelTrustRecord {
                contract_version: 0,
                ..record(2)
            },
            PanelTrustRecord {
                directory: String::new(),
                ..record(2)
            },
            PanelTrustRecord {
                directory: "x".repeat(MAX_DIRECTORY_BYTES + 1),
                ..record(2)
            },
        ];
        for record in invalid {
            let error = storage
                .transaction(|tx| tx.upsert_panel_trust(&record))
                .unwrap_err();
            assert!(matches!(error, StorageError::InvalidInput(_)), "{record:?}");
        }
        assert!(storage.panel_trust().unwrap().is_empty());
    }

    #[test]
    fn approvals_are_bounded_but_existing_keys_can_be_replaced() {
        let root = tempfile::tempdir().unwrap();
        let mut storage = Storage::open(root.path().join("private")).unwrap();
        storage
            .transaction(|tx| {
                for seed in 0..MAX_PANEL_TRUST as u8 {
                    tx.upsert_panel_trust(&record(seed))?;
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(
            storage.transaction(|tx| tx.upsert_panel_trust(&record(200))),
            Err(StorageError::InvalidInput("panel trust limit"))
        );
        let replaced = PanelTrustRecord {
            capabilities: 2,
            ..record(0)
        };
        storage
            .transaction(|tx| tx.upsert_panel_trust(&replaced))
            .unwrap();
        let stored = storage.panel_trust().unwrap();
        assert_eq!(stored.len(), MAX_PANEL_TRUST);
        assert!(stored.contains(&replaced));
    }

    #[test]
    fn schema_rejects_damaged_rows_written_outside_the_api() {
        let root = tempfile::tempdir().unwrap();
        let storage = Storage::open(root.path().join("private")).unwrap();
        for values in [
            "(3, '0000000000000000000000000000000000000000000000000000000000000001', 1, 1, 1, 1, 0, 'C:\\x')",
            "(1, 'short', 1, 1, 1, 1, 0, 'C:\\x')",
            "(1, '000000000000000000000000000000000000000000000000000000000000000G', 1, 1, 1, 1, 0, 'C:\\x')",
            "(1, '0000000000000000000000000000000000000000000000000000000000000001', 1, 1, 0, 1, 0, 'C:\\x')",
            "(1, '0000000000000000000000000000000000000000000000000000000000000001', 1, 1, 65536, 1, 0, 'C:\\x')",
            "(1, '0000000000000000000000000000000000000000000000000000000000000001', 1, 3, 1, 1, 0, 'C:\\x')",
            "(1, '0000000000000000000000000000000000000000000000000000000000000001', 1, 1, 1, 1, 0, '')",
            "(1, '0000000000000000000000000000000000000000000000000000000000000001', 1, 1, 'x', 1, 0, 'C:\\x')",
        ] {
            assert!(
                storage
                    .connection
                    .execute(&format!("INSERT INTO panel_trust VALUES {values}"), [])
                    .is_err(),
                "{values}"
            );
        }
        assert!(storage.panel_trust().unwrap().is_empty());
    }
}
