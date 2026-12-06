CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY CHECK (version > 0)
) STRICT;
CREATE TABLE sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    provider INTEGER NOT NULL CHECK (provider IN (1, 2)),
    provider_session_id TEXT NOT NULL CHECK (length(CAST(provider_session_id AS BLOB)) BETWEEN 1 AND 512),
    configuration_id TEXT,
    workspace_id TEXT,
    state INTEGER NOT NULL CHECK (state BETWEEN 0 AND 3),
    attention INTEGER CHECK (attention BETWEEN 1 AND 3),
    lifecycle INTEGER NOT NULL CHECK (lifecycle IN (0, 1)),
    last_seen_utc INTEGER NOT NULL,
    state_changed_utc INTEGER CHECK (state_changed_utc <= last_seen_utc),
    last_activity_category INTEGER CHECK (last_activity_category BETWEEN 1 AND 6),
    last_activity_utc INTEGER CHECK (last_activity_utc <= last_seen_utc),
    CHECK ((state = 2) = (attention IS NOT NULL)),
    CHECK ((last_activity_category IS NULL) = (last_activity_utc IS NULL)),
    UNIQUE (provider, provider_session_id)
) STRICT;
CREATE INDEX sessions_last_seen ON sessions (last_seen_utc, id);
CREATE TABLE session_events (
    receipt_order INTEGER PRIMARY KEY AUTOINCREMENT,
    provider INTEGER NOT NULL CHECK (provider IN (1, 2)),
    provider_session_id TEXT,
    kind INTEGER NOT NULL CHECK (kind BETWEEN 0 AND 9),
    attention INTEGER CHECK (attention BETWEEN 1 AND 3),
    activity_category INTEGER CHECK (activity_category BETWEEN 1 AND 6),
    evidence INTEGER NOT NULL CHECK (evidence IN (0, 1)),
    received_utc INTEGER NOT NULL,
    trusted_occurred_utc INTEGER,
    trusted_provider_event_id TEXT,
    trusted_sequence INTEGER CHECK (trusted_sequence IS NULL OR (trusted_sequence >= 0 AND provider_session_id IS NOT NULL)),
    CHECK ((kind = 2) = (activity_category IS NOT NULL)),
    CHECK ((kind = 3) = (attention IS NOT NULL)),
    UNIQUE (receipt_order, provider, provider_session_id),
    FOREIGN KEY (provider, provider_session_id) REFERENCES sessions (provider, provider_session_id)
        ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED
) STRICT;
CREATE UNIQUE INDEX events_trusted_session ON session_events (provider, provider_session_id, trusted_provider_event_id)
    WHERE provider_session_id IS NOT NULL AND trusted_provider_event_id IS NOT NULL;
CREATE UNIQUE INDEX events_trusted_unassociated ON session_events (provider, trusted_provider_event_id)
    WHERE provider_session_id IS NULL AND trusted_provider_event_id IS NOT NULL;
CREATE INDEX events_by_session ON session_events (provider, provider_session_id, receipt_order);
CREATE INDEX events_received ON session_events (received_utc, receipt_order);
CREATE TABLE notifications (
    receipt_order INTEGER PRIMARY KEY,
    provider INTEGER NOT NULL,
    provider_session_id TEXT NOT NULL,
    priority INTEGER NOT NULL CHECK (priority IN (1, 2)),
    kind INTEGER NOT NULL CHECK (kind BETWEEN 0 AND 3),
    created_utc INTEGER NOT NULL,
    read_at_utc INTEGER CHECK (read_at_utc >= created_utc),
    dismissed_at_utc INTEGER CHECK (dismissed_at_utc >= created_utc),
    CHECK ((kind = 0) = (priority = 2)),
    FOREIGN KEY (receipt_order, provider, provider_session_id)
        REFERENCES session_events (receipt_order, provider, provider_session_id) ON DELETE CASCADE,
    FOREIGN KEY (provider, provider_session_id)
        REFERENCES sessions (provider, provider_session_id) ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED
) STRICT;
CREATE INDEX notifications_active ON notifications (receipt_order) WHERE dismissed_at_utc IS NULL;
CREATE INDEX notifications_created ON notifications (created_utc, receipt_order);
CREATE TABLE settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    retention_days INTEGER NOT NULL CHECK (retention_days IN (7, 30))
) STRICT;
