CREATE TABLE session_attention_turns (
    provider INTEGER NOT NULL,
    provider_session_id TEXT NOT NULL,
    turn TEXT NOT NULL CHECK (length(CAST(turn AS BLOB)) BETWEEN 1 AND 512),
    PRIMARY KEY (provider, provider_session_id),
    FOREIGN KEY (provider, provider_session_id) REFERENCES sessions (provider, provider_session_id) ON DELETE CASCADE
) STRICT;
