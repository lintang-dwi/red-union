-- Initial Red Union Control Plane schema (Phase 0)

CREATE TABLE IF NOT EXISTS nodes (
    id TEXT PRIMARY KEY NOT NULL,
    hostname TEXT NOT NULL UNIQUE,
    role TEXT NOT NULL CHECK (role IN ('master', 'agent')),
    status TEXT NOT NULL CHECK (status IN ('online', 'degraded', 'offline')),
    os_name TEXT NOT NULL,
    os_version TEXT NOT NULL,
    agent_version TEXT,
    last_heartbeat_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY NOT NULL,
    idempotency_key TEXT NOT NULL UNIQUE,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE RESTRICT,
    operation TEXT NOT NULL,
    parameters_json TEXT NOT NULL,
    state TEXT NOT NULL CHECK (
        state IN (
            'queued',
            'dispatched',
            'running',
            'succeeded',
            'failed',
            'waiting_retry',
            'cancelled'
        )
    ),
    actor TEXT NOT NULL,
    timeout_secs INTEGER NOT NULL,
    retry_count INTEGER NOT NULL DEFAULT 0,
    max_retries INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    dispatched_at TEXT,
    started_at TEXT,
    completed_at TEXT,
    result_json TEXT,
    error_summary TEXT
);

CREATE INDEX IF NOT EXISTS idx_jobs_node_state ON jobs(node_id, state);
CREATE INDEX IF NOT EXISTS idx_jobs_created_at ON jobs(created_at DESC);

CREATE TABLE IF NOT EXISTS audit_events (
    id TEXT PRIMARY KEY NOT NULL,
    actor TEXT NOT NULL,
    node_id TEXT REFERENCES nodes(id) ON DELETE SET NULL,
    operation TEXT NOT NULL,
    sanitized_params_json TEXT NOT NULL,
    outcome TEXT NOT NULL,
    details TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_events_created_at ON audit_events(created_at DESC);
