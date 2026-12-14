# 05 — Backend API & Operation Audit (traced paths)

## Registered TypedOperations (`crates/operation-registry/src/lib.rs`)
package.{install,remove,inspect}; php.{install_version,manage_service,install_extension,update_config,read_logs}; webserver.{install,test_config,manage_service}; database.{install_engine,manage_service,create,drop,user_create,user_drop}; website.{provision,remove,suspend,unsuspend,alias_add,alias_remove,issue_ssl,renew_ssl,health_check,set_quota,toggle_waf}; backup.{create,restore,offsite_sync}; cron.{upsert,remove}; git.deploy; firewall.{allow_port,deny_port}; storage.inspect; docker.status; sftp.configure_user. `ServiceAction` = Status/Start/Stop/Reload/Restart/Enable/Disable.
No operation exists for: redis, memcached, postgresql service control, application config write, log read, version switch, FPM pool edit, ftp, phpMyAdmin.

## Axum routes (`apps/control-plane/src/api/mod.rs`)
Core: health, setup, auth, nodes(+capabilities), dns, agent/*, manifests, **software/installed**, **applications/* (8)**, monitoring, audit, jobs(+stream), websites.

## Path trace A — Service control (works end-to-end by design)
`ServiceManageModal.dispatchService` → `fleet.dispatchJob` → `POST /api/v1/jobs` (`jobs.rs: AuthUser` + `Permission::DispatchHostingJob`) → `TypedOperation::parse_and_validate` → audit + job row → Master `local_node` or Agent queue → `crates/job-engine` `WebServerManageService` (line ~220) → `crates/webserver-manager` (`systemctl` via `AllowedBinary::Systemctl`, explicit args) → result in job. Status: **PARTIAL** (tested only through unit/integration mocks, not live) and limited to nginx, apache2, mysql, mariadb.

## Path trace B — Application config/status/logs (the "Application Management" API)
`ServiceManageModal` raw `fetch` → `GET/PUT /api/v1/applications/{id}/…` → `applications.rs` handler → **direct** `tokio::process::Command` (`systemctl show`, `journalctl`, `tail`, `nginx -t`, `apache2ctl configtest`) and `tokio::fs` (read/write `/etc/nginx/nginx.conf` etc.).
Verified defects:
1. **No authentication/RBAC**: 0 `AuthUser` occurrences in `applications.rs`; `PUT /applications/{id}/config` rewrites system config files for anyone who can reach the API.
2. **Bypasses TypedOperation, Job Engine, audit** and the restricted `operation-executor`/`AllowedBinary` allowlist (commands spawned inline).
3. **Not node-aware**: no `node_id` anywhere; acts on the Control Plane host only. A Worker selected in the UI still shows Master data.
4. **Rollback incomplete**: on validation failure it rewrites the old content but does not re-validate or reload; success path does not reload the service; backups under `/opt/red-union/webserver/backups` are never pruned.
5. **Capability registry is declarative, not evidential**: `capabilities_for` sets `alarm`, `watchdog`, `port_management` = true for nginx/apache/redis/memcached though no such feature exists; `config_rollback:false` for nginx contradicts the working restore route.
6. Redis/PostgreSQL/PHP `allowlisted_config_path` entries exist (e.g. `/etc/redis/redis.conf`, hard-coded PostgreSQL 16 path) yet config-validation returns "No validation command" so edits are written unvalidated.
7. No Rust tests reference the `applications` handlers.

## Path trace C — Installed-software detection
`GET /api/v1/software/installed` (`manifests.rs:get_installed_software`) runs `dpkg-query` on the Master and merges successful job history; no `node_id`, no `AuthUser`. UI badges (Install/Manage/Host Installed) are therefore **Master state presented for any node**.

## Path trace D — PHP
`PhpManageModal` → `php.update_config` (`crates/php-manager::update_php_ini`) and `php.read_logs` (`read_php_fpm_logs`, returned as job `summary`). Real, node-aware via jobs. Other tabs unverified.

## Path trace E — Monitoring
`GET /api/v1/monitoring` (no auth) from `crates/monitoring` (`collect_local_metrics`, `list_fleet_snapshots`, `evaluate_alerts`). Node-level only; no per-application metrics.

## Missing-link summary
| Feature | Missing link |
|---|---|
| Nginx/Redis optimization Apply | UI→(none); no API, no operation |
| Redis persistence | UI only |
| Redis/Memcached/PostgreSQL service control | no TypedOperation |
| Alarm / Watchdog | no module at all |
| Version switch | no operation, no manifest model for multiple versions per app |
| Application config on Workers | no operation (config is Master-file API) |
| Audit for config writes | none |
