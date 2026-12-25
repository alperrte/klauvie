CREATE TABLE session_tasks (
    provider INTEGER NOT NULL,
    provider_session_id TEXT NOT NULL,
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 15),
    task_id TEXT NOT NULL CHECK (length(CAST(task_id AS BLOB)) BETWEEN 1 AND 128),
    kind INTEGER NOT NULL CHECK (kind BETWEEN 1 AND 3),
    since_utc INTEGER NOT NULL,
    independent INTEGER NOT NULL CHECK (independent IN (0, 1)),
    PRIMARY KEY (provider, provider_session_id, position),
    FOREIGN KEY (provider, provider_session_id) REFERENCES sessions (provider, provider_session_id) ON DELETE CASCADE
) STRICT;
