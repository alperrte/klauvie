use klauvie_core::SessionStateMachine;
use klauvie_domain::SessionKey;
use rusqlite::{OptionalExtension, params};

use crate::{Result, StorageError, WriteTransaction, sessions, values::provider};

impl WriteTransaction<'_> {
    pub fn session_checkpoint(&self, key: &SessionKey) -> Result<Option<SessionStateMachine>> {
        let Some(saved) = sessions::last_known(self.connection, key)? else {
            return Ok(None);
        };
        let watermark: Option<i64> = self
            .connection
            .query_row(
                "SELECT trusted_sequence FROM session_sequence_watermarks
             WHERE provider = ?1 AND provider_session_id = ?2",
                params![provider(key.provider), key.session_id.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        let watermark = watermark
            .map(u64::try_from)
            .transpose()
            .map_err(|_| StorageError::InvalidSchema)?;
        Ok(Some(SessionStateMachine::restore(saved.session, watermark)))
    }

    pub fn save_checkpoint(&self, machine: &SessionStateMachine) -> Result<()> {
        let snapshot = machine.snapshot();
        self.save_session(snapshot)?;
        if let Some(sequence) = machine.latest_trusted_sequence() {
            let sequence = i64::try_from(sequence)
                .map_err(|_| StorageError::InvalidInput("provider sequence"))?;
            self.connection.execute(
                "INSERT INTO session_sequence_watermarks VALUES (?1, ?2, ?3)
                 ON CONFLICT (provider, provider_session_id) DO UPDATE
                 SET trusted_sequence = max(trusted_sequence, excluded.trusted_sequence)",
                params![
                    provider(snapshot.key.provider),
                    snapshot.key.session_id.as_str(),
                    sequence
                ],
            )?;
        }
        Ok(())
    }
}
