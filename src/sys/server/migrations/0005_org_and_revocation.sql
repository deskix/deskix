CREATE TABLE IF NOT EXISTS org_settings (
    id TEXT PRIMARY KEY NOT NULL CHECK (id = 'default'),
    name TEXT NOT NULL DEFAULT 'Organization',
    policy_json TEXT NOT NULL DEFAULT '{}',
    custom_nix TEXT NOT NULL DEFAULT '',
    channel TEXT NOT NULL DEFAULT 'nixos-26.05',
    updated_at INTEGER NOT NULL DEFAULT 0
);

INSERT OR IGNORE INTO org_settings (id, name, policy_json, custom_nix, channel, updated_at)
VALUES ('default', 'Organization', '{}', '', 'nixos-26.05', 0);

CREATE TABLE IF NOT EXISTS revoked_keys (
    public_key TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL DEFAULT '',
    hostname TEXT NOT NULL DEFAULT '',
    revoked_by TEXT NOT NULL DEFAULT '',
    reason TEXT NOT NULL DEFAULT '',
    revoked_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_revoked_keys_at ON revoked_keys (revoked_at DESC);
