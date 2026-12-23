DELETE FROM sessions
WHERE state = 0 AND lifecycle = 0
  AND state_changed_utc IS NULL AND last_activity_utc IS NULL
  AND EXISTS (SELECT 1 FROM session_events e
      WHERE e.provider = sessions.provider AND e.provider_session_id = sessions.provider_session_id)
  AND NOT EXISTS (SELECT 1 FROM session_events e
      WHERE e.provider = sessions.provider AND e.provider_session_id = sessions.provider_session_id
        AND (e.kind <> 5 OR e.trusted_sequence IS NOT NULL))
  AND NOT EXISTS (SELECT 1 FROM session_sequence_watermarks w
      WHERE w.provider = sessions.provider AND w.provider_session_id = sessions.provider_session_id)
  AND NOT EXISTS (SELECT 1 FROM session_labels l
      WHERE l.provider = sessions.provider AND l.provider_session_id = sessions.provider_session_id
        AND l.name IS NOT NULL)
  AND NOT EXISTS (SELECT 1 FROM session_titles t
      WHERE t.provider = sessions.provider AND t.provider_session_id = sessions.provider_session_id);
