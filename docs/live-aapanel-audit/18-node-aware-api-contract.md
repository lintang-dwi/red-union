# 18 — Node-Aware Application API Contract

## Node Resolution (`apps/control-plane/src/api/nodes.rs`)
- Added `NodeTarget` and `resolve_target_node(pool, Option<Uuid>)`:
  - Explicit `node_id` validates existence in `nodes` (`404 NotFound` with `code: "not_found"` if absent).
  - Omitted `node_id` resolves the registered Master node (`role = 'master'`).

## Master vs Worker Isolation
- **Master (`NodeRole::Master`)**: Executes local inspection (`systemctl show`, `/var/log/*`, `/etc/*`) or typed config mutations (`ApplicationConfigWrite`, `ApplicationConfigRestore`, `ApplicationConfigValidate`) via `execute_typed_operation` (`execution_target: "master_local"`).
- **Offline Worker (`NodeRole::Agent`, `status = "offline"`)**: Rejected cleanly with HTTP `503 Service Unavailable` (`code: "node_unavailable"`).
- **Online Worker (`NodeRole::Agent`, `status = "online"`)**:
  - `GET /software/installed?node_id=...`: returns Worker-scoped succeeded `package.install` jobs and `host_discovery_supported: false` (never executes Master's `dpkg-query`).
  - `GET /applications/{id}/status|health`: reads that Worker's latest `node_snapshots.active_services_json` (`data_source: "agent_snapshot"`).
  - `GET /applications/{id}/config|logs|config/history`: returns HTTP `503` (`code: "application_unavailable"`) — Master's files are never substituted for a Worker.
  - `PUT /applications/{id}/config`, `POST .../validate`, `POST .../restore`: enqueues the `TypedOperation` job into the remote Agent's signed queue and records an audit event (`execution_target: "remote_agent"`).

## Typed Operations Added (`crates/operation-registry/src/lib.rs`, `crates/job-engine/src/lib.rs`)
- `ManagedAppId` closed enum (`nginx`, `apache2`, `php-8.1..8.4`, `mysql-server`, `mariadb-server`, `postgresql`, `redis-server`, `memcached`).
- `TypedOperation::ApplicationConfigWrite` (`application.config_write`): 256 KiB cap, NUL-byte rejection, atomic write (`write_with_backup`) + validation + automatic `restore_backup` rollback on failure.
- `TypedOperation::ApplicationConfigRestore` (`application.config_restore`): strict `backup_name` validation (rejects `..`, `/`, `\`, mismatched prefix).
- `TypedOperation::ApplicationConfigValidate` (`application.config_validate`): runs `AllowedBinary::{Nginx, Apache2Ctl, PhpFpm81..84}`.
