CREATE TABLE session_agents (
    provider INTEGER NOT NULL,
    provider_session_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 7),
    agent_id TEXT NOT NULL CHECK (length(CAST(agent_id AS BLOB)) BETWEEN 1 AND 128),
    kind INTEGER NOT NULL CHECK (kind BETWEEN 1 AND 4),
    name TEXT CHECK (length(CAST(name AS BLOB)) BETWEEN 1 AND 64),
    PRIMARY KEY (provider, provider_session_id, position),
    UNIQUE (provider, provider_session_id, agent_id),
    FOREIGN KEY (provider, provider_session_id) REFERENCES sessions (provider, provider_session_id) ON DELETE CASCADE
) STRICT;
