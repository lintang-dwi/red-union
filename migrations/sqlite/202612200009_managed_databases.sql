CREATE TABLE IF NOT EXISTS managed_databases (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL,
    engine TEXT NOT NULL,
    database_name TEXT NOT NULL,
    username TEXT NOT NULL DEFAULT '-',
    host TEXT NOT NULL DEFAULT 'localhost',
    created_at TEXT NOT NULL,
    UNIQUE(node_id, engine, database_name)
);

CREATE INDEX IF NOT EXISTS idx_managed_databases_node_engine
    ON managed_databases(node_id, engine, created_at DESC);
