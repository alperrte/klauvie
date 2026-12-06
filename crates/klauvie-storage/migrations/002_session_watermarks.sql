CREATE TABLE session_sequence_watermarks (
    provider INTEGER NOT NULL,
    provider_session_id TEXT NOT NULL,
    trusted_sequence INTEGER NOT NULL CHECK (trusted_sequence >= 0),
    PRIMARY KEY (provider, provider_session_id),
    FOREIGN KEY (provider, provider_session_id) REFERENCES sessions (provider, provider_session_id) ON DELETE CASCADE
) STRICT;
INSERT INTO session_sequence_watermarks (provider, provider_session_id, trusted_sequence)
SELECT provider, provider_session_id, max(trusted_sequence)
FROM session_events
WHERE provider_session_id IS NOT NULL AND trusted_sequence IS NOT NULL
GROUP BY provider, provider_session_id;
