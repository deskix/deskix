ALTER TABLE groups ADD COLUMN channel TEXT NOT NULL DEFAULT 'nixos-26.05';

ALTER TABLE nodes ADD COLUMN policy_json TEXT NOT NULL DEFAULT '{}';
ALTER TABLE nodes ADD COLUMN custom_nix TEXT NOT NULL DEFAULT '';
ALTER TABLE nodes ADD COLUMN hardware_nix TEXT NOT NULL DEFAULT '';
ALTER TABLE nodes ADD COLUMN cache_token TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS generations (
    id TEXT PRIMARY KEY NOT NULL,
    target_type TEXT NOT NULL,
    target_id TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    policy_snapshot TEXT NOT NULL,
    custom_nix_snapshot TEXT NOT NULL DEFAULT '',
    store_path TEXT NOT NULL DEFAULT '',
    closure_signature TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'building',
    error_message TEXT NOT NULL DEFAULT '',
    build_log TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    finished_at INTEGER
);

CREATE INDEX IF NOT EXISTS idx_generations_target
    ON generations (target_type, target_id, created_at DESC);

CREATE TABLE IF NOT EXISTS secrets (
    id TEXT PRIMARY KEY NOT NULL,
    scope_type TEXT NOT NULL,
    scope_id TEXT NOT NULL,
    name TEXT NOT NULL,
    nonce_hex TEXT NOT NULL,
    ciphertext_hex TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE (scope_type, scope_id, name)
);

CREATE TABLE IF NOT EXISTS audit_logs (
    id TEXT PRIMARY KEY NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    details TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_logs_created
    ON audit_logs (created_at DESC);
