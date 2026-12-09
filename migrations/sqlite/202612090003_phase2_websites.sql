-- Phase 2 Control Plane schema: Website & domain inventory, per-site isolation metadata, and SSL status.

CREATE TABLE IF NOT EXISTS websites (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    domain TEXT NOT NULL,
    site_slug TEXT NOT NULL,
    linux_user TEXT NOT NULL,
    document_root TEXT NOT NULL,
    webserver TEXT NOT NULL CHECK (webserver IN ('nginx', 'apache')),
    php_version TEXT,
    fpm_socket TEXT,
    ssl_enabled INTEGER NOT NULL DEFAULT 0,
    ssl_expires_at TEXT,
    status TEXT NOT NULL DEFAULT 'provisioning' CHECK (status IN ('provisioning', 'active', 'error', 'removing')),
    created_at TEXT NOT NULL,
    UNIQUE(node_id, domain),
    UNIQUE(node_id, site_slug)
);

CREATE INDEX IF NOT EXISTS idx_websites_node_id ON websites(node_id);
