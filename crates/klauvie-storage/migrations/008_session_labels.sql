CREATE TABLE session_labels (
    provider INTEGER NOT NULL,
    provider_session_id TEXT NOT NULL,
    project_key TEXT CHECK (length(CAST(project_key AS BLOB)) BETWEEN 1 AND 512),
    ordinal INTEGER NOT NULL CHECK (ordinal >= 1),
    name TEXT CHECK (length(name) BETWEEN 1 AND 64),
    hidden_utc INTEGER,
    PRIMARY KEY (provider, provider_session_id),
    FOREIGN KEY (provider, provider_session_id) REFERENCES sessions (provider, provider_session_id) ON DELETE CASCADE
) STRICT;
CREATE INDEX session_labels_project ON session_labels (project_key, ordinal);
INSERT INTO session_labels (provider, provider_session_id, project_key, ordinal)
SELECT provider, provider_session_id, project_key,
       row_number() OVER (PARTITION BY project_key ORDER BY id)
FROM (
    SELECT id, provider, provider_session_id,
           CASE
               WHEN workspace_id IS NULL THEN NULL
               WHEN rtrim(replace(workspace_id, '/', '\'), '\') = '' THEN replace(workspace_id, '/', '\')
               ELSE lower(rtrim(replace(workspace_id, '/', '\'), '\'))
           END AS project_key
    FROM sessions
);
