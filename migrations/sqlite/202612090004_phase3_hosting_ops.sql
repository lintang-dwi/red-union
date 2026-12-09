-- Phase 3 Control Plane schema: Backup metadata and scheduled cron jobs.

CREATE TABLE IF NOT EXISTS backups (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    site_slug TEXT NOT NULL,
    archive_name TEXT NOT NULL,
    retention_days INTEGER NOT NULL DEFAULT 7,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_backups_node_site ON backups(node_id, site_slug);

CREATE TABLE IF NOT EXISTS cron_jobs (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    job_slug TEXT NOT NULL,
    site_slug TEXT NOT NULL,
    schedule TEXT NOT NULL,
    command_kind TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE(node_id, job_slug)
);
