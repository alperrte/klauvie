CREATE TABLE usage_accounts (
    provider INTEGER NOT NULL CHECK (provider IN (1, 2)),
    account TEXT NOT NULL CHECK (length(account) = 64 AND account NOT GLOB '*[^0-9a-f]*'),
    ordinal INTEGER NOT NULL CHECK (ordinal >= 1),
    read_utc INTEGER NOT NULL,
    PRIMARY KEY (provider, account),
    UNIQUE (provider, ordinal)
) STRICT;
CREATE TABLE usage_windows (
    provider INTEGER NOT NULL,
    account TEXT NOT NULL,
    period_minutes INTEGER NOT NULL CHECK (period_minutes BETWEEN 1 AND 527040),
    used INTEGER NOT NULL CHECK (used BETWEEN 0 AND 10000),
    resets_utc INTEGER,
    read_utc INTEGER NOT NULL,
    PRIMARY KEY (provider, account, period_minutes),
    FOREIGN KEY (provider, account) REFERENCES usage_accounts (provider, account) ON DELETE CASCADE
) STRICT;
CREATE TABLE usage_notices (
    id INTEGER PRIMARY KEY,
    provider INTEGER NOT NULL,
    account TEXT NOT NULL,
    period_minutes INTEGER NOT NULL CHECK (period_minutes BETWEEN 1 AND 527040),
    kind INTEGER NOT NULL CHECK (kind IN (0, 75, 90, 100)),
    resets_utc INTEGER,
    created_utc INTEGER NOT NULL,
    FOREIGN KEY (provider, account) REFERENCES usage_accounts (provider, account) ON DELETE CASCADE
) STRICT;
CREATE INDEX usage_notices_period ON usage_notices (provider, account, period_minutes, created_utc);
CREATE TABLE usage_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    notices INTEGER NOT NULL CHECK (notices IN (0, 1))
) STRICT;
INSERT INTO usage_settings VALUES (1, 1);
CREATE TABLE session_titles (
    provider INTEGER NOT NULL,
    provider_session_id TEXT NOT NULL,
    title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 64),
    PRIMARY KEY (provider, provider_session_id),
    FOREIGN KEY (provider, provider_session_id) REFERENCES sessions (provider, provider_session_id) ON DELETE CASCADE
) STRICT;
