CREATE TABLE usage_sources (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    claude_account INTEGER NOT NULL CHECK (claude_account IN (0, 1))
) STRICT;
INSERT INTO usage_sources VALUES (1, 0);
