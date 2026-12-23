CREATE TABLE session_stops (
    provider INTEGER NOT NULL,
    provider_session_id TEXT NOT NULL,
    PRIMARY KEY (provider, provider_session_id),
    FOREIGN KEY (provider, provider_session_id) REFERENCES sessions (provider, provider_session_id) ON DELETE CASCADE
) STRICT;
