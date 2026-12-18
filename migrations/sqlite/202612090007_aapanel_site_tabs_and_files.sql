-- aaPanel-parity backend: structured website modification tabs and file-manager favorites.

CREATE TABLE IF NOT EXISTS site_domains (
    id TEXT PRIMARY KEY NOT NULL,
    website_id TEXT NOT NULL REFERENCES websites(id) ON DELETE CASCADE,
    domain TEXT NOT NULL,
    port INTEGER NOT NULL DEFAULT 80,
    wildcard INTEGER NOT NULL DEFAULT 0,
    is_primary INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    UNIQUE(website_id, domain, port)
);

CREATE INDEX IF NOT EXISTS idx_site_domains_website_id ON site_domains(website_id);

CREATE TABLE IF NOT EXISTS site_settings (
    website_id TEXT PRIMARY KEY NOT NULL REFERENCES websites(id) ON DELETE CASCADE,
    subdirectory TEXT NOT NULL DEFAULT '',
    running_directory TEXT NOT NULL DEFAULT '/',
    anti_xss INTEGER NOT NULL DEFAULT 0,
    write_access_log INTEGER NOT NULL DEFAULT 1,
    session_isolation INTEGER NOT NULL DEFAULT 0,
    default_documents_json TEXT NOT NULL DEFAULT '["index.php","index.html","index.htm"]',
    rewrite_rules TEXT NOT NULL DEFAULT '',
    rewrite_template TEXT NOT NULL DEFAULT '0.Current',
    redirect_404 TEXT NOT NULL DEFAULT '',
    hotlink_json TEXT NOT NULL DEFAULT '{}',
    maintenance_json TEXT NOT NULL DEFAULT '{}',
    git_repo_url TEXT NOT NULL DEFAULT '',
    git_branch TEXT NOT NULL DEFAULT 'main',
    git_run_composer INTEGER NOT NULL DEFAULT 0,
    composer_no_dev INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS site_limit_access (
    id TEXT PRIMARY KEY NOT NULL,
    website_id TEXT NOT NULL REFERENCES websites(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    path TEXT NOT NULL,
    auth_user TEXT NOT NULL,
    auth_hash TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE(website_id, name)
);

CREATE INDEX IF NOT EXISTS idx_site_limit_access_website_id ON site_limit_access(website_id);

CREATE TABLE IF NOT EXISTS site_redirects (
    id TEXT PRIMARY KEY NOT NULL,
    website_id TEXT NOT NULL REFERENCES websites(id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    target TEXT NOT NULL,
    redirect_type TEXT NOT NULL DEFAULT '301' CHECK (redirect_type IN ('301', '302')),
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_site_redirects_website_id ON site_redirects(website_id);

CREATE TABLE IF NOT EXISTS site_reverse_proxies (
    id TEXT PRIMARY KEY NOT NULL,
    website_id TEXT NOT NULL REFERENCES websites(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    proxy_dir TEXT NOT NULL,
    target_url TEXT NOT NULL,
    cache_enabled INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    UNIQUE(website_id, name)
);

CREATE INDEX IF NOT EXISTS idx_site_reverse_proxies_website_id ON site_reverse_proxies(website_id);

CREATE TABLE IF NOT EXISTS site_rewrite_templates (
    name TEXT PRIMARY KEY NOT NULL,
    content TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS file_favorites (
    id TEXT PRIMARY KEY NOT NULL,
    path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL
);
