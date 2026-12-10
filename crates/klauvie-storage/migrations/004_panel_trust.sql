CREATE TABLE panel_trust (
    provider INTEGER NOT NULL CHECK (provider IN (1, 2)),
    configuration_id TEXT NOT NULL CHECK (length(configuration_id) = 64 AND configuration_id NOT GLOB '*[^0-9a-f]*'),
    scope INTEGER NOT NULL CHECK (scope IN (1, 2)),
    surface INTEGER NOT NULL CHECK (surface IN (1, 2)),
    capabilities INTEGER NOT NULL CHECK (capabilities BETWEEN 1 AND 65535),
    contract_version INTEGER NOT NULL CHECK (contract_version BETWEEN 1 AND 65535),
    approved_utc INTEGER NOT NULL,
    directory TEXT NOT NULL CHECK (length(CAST(directory AS BLOB)) BETWEEN 1 AND 32767),
    PRIMARY KEY (provider, configuration_id)
) STRICT, WITHOUT ROWID;
