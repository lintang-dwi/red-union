-- ISPConfig-inspired multi-server capabilities, service assignment, and optional DNS management

CREATE TABLE IF NOT EXISTS node_capabilities (
    node_id TEXT PRIMARY KEY REFERENCES nodes(id) ON DELETE CASCADE,
    roles_json TEXT NOT NULL DEFAULT '["web","database"]',
    php_versions_json TEXT NOT NULL DEFAULT '[]',
    web_servers_json TEXT NOT NULL DEFAULT '["nginx"]',
    databases_json TEXT NOT NULL DEFAULT '["mariadb"]',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS dns_zones (
    id TEXT PRIMARY KEY,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    zone TEXT NOT NULL UNIQUE,
    primary_ns TEXT NOT NULL,
    admin_email TEXT NOT NULL,
    ttl INTEGER NOT NULL DEFAULT 3600,
    sync_status TEXT NOT NULL DEFAULT 'pending',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS dns_records (
    id TEXT PRIMARY KEY,
    zone_id TEXT NOT NULL REFERENCES dns_zones(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    record_type TEXT NOT NULL,
    value TEXT NOT NULL,
    ttl INTEGER NOT NULL DEFAULT 3600,
    created_at TEXT NOT NULL
);
