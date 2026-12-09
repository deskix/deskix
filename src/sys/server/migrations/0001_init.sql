CREATE TABLE IF NOT EXISTS groups (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    policy_json TEXT NOT NULL DEFAULT '{}',
    custom_nix TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO groups (id, name, policy_json, custom_nix, created_at)
VALUES ('default', 'Default Workstations', '{}', '', 0);

CREATE TABLE IF NOT EXISTS nodes (
    id TEXT PRIMARY KEY NOT NULL,
    hostname TEXT NOT NULL,
    group_id TEXT NOT NULL REFERENCES groups(id),
    public_key TEXT NOT NULL UNIQUE,
    hardware_json TEXT NOT NULL DEFAULT '{}',
    current_store_path TEXT NOT NULL DEFAULT '',
    desired_store_path TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'offline',
    last_seen INTEGER,
    telemetry_json TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS bindings (
    id TEXT PRIMARY KEY NOT NULL,
    bind_code TEXT NOT NULL UNIQUE,
    hostname TEXT NOT NULL,
    public_key TEXT NOT NULL UNIQUE,
    hardware_json TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'pending',
    assigned_node_id TEXT,
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
