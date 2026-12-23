CREATE TABLE onboarding (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  status INTEGER NOT NULL CHECK (status BETWEEN 0 AND 4),
  step INTEGER NOT NULL CHECK (step >= 1),
  skipped_steps INTEGER NOT NULL CHECK (skipped_steps >= 0),
  flow_version INTEGER NOT NULL CHECK (flow_version >= 1),
  started_utc INTEGER,
  finished_utc INTEGER,
  CHECK (status <> 1 OR started_utc IS NOT NULL),
  CHECK ((status IN (2, 3)) = (finished_utc IS NOT NULL))
) STRICT;
INSERT INTO onboarding VALUES (1, 4, 1, 0, 1, NULL, NULL);
