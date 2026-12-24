use klauvie_core::SessionStateMachine;
use klauvie_domain::{AgentState, AttentionKind, EventKind, Session, SessionKey, TurnId};
use rusqlite::{OptionalExtension, params};

use crate::{
    Result, StorageError, WriteTransaction,
    events::encode_kind,
    sessions,
    values::{provider, to_utc},
};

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
        let turn: Option<String> = self
            .connection
            .query_row(
                "SELECT turn FROM session_attention_turns
             WHERE provider = ?1 AND provider_session_id = ?2",
                params![provider(key.provider), key.session_id.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        let turn = turn
            .map(|value| TurnId::new(&value))
            .transpose()
            .map_err(|_| StorageError::InvalidSchema)?;
        let asked_again = self.asked_again(&saved.session)?;
        Ok(Some(SessionStateMachine::restore(
            saved.session,
            watermark,
            turn,
            asked_again,
        )))
    }

    /// Whether more than one verified request arrived since the session began to wait. The state
    /// shows only the first one, and the event log knows the rest.
    fn asked_again(&self, session: &Session) -> Result<bool> {
        let (AgentState::NeedsAttention(_), Some(since)) =
            (session.state, session.state_changed_at)
        else {
            return Ok(false);
        };
        let (attention, _, _) = encode_kind(EventKind::Attention(AttentionKind::Question));
        Ok(self.connection.query_row(
            "SELECT count(*) > 1 FROM session_events
             WHERE provider = ?1 AND provider_session_id = ?2 AND kind = ?3 AND evidence = 1
                AND received_utc >= ?4",
            params![
                provider(session.key.provider),
                session.key.session_id.as_str(),
                attention,
                to_utc(since)?
            ],
            |row| row.get(0),
        )?)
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
        match machine.state_turn() {
            Some(turn) => self.connection.execute(
                "INSERT INTO session_attention_turns VALUES (?1, ?2, ?3)
                 ON CONFLICT (provider, provider_session_id) DO UPDATE SET turn = excluded.turn",
                params![
                    provider(snapshot.key.provider),
                    snapshot.key.session_id.as_str(),
                    turn.as_str()
                ],
            )?,
            None => self.connection.execute(
                "DELETE FROM session_attention_turns
                 WHERE provider = ?1 AND provider_session_id = ?2",
                params![
                    provider(snapshot.key.provider),
                    snapshot.key.session_id.as_str()
                ],
            )?,
        };
        Ok(())
    }
}
