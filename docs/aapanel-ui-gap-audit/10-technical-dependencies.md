# 10 — Technical Dependencies

```
0.1 Auth on read endpoints ─┐
0.4 Centralise fetch        ├─► 1.1 Capability descriptors ─► 1.x tab-level features
0.2 App ops (TypedOperation)┤
0.3 Node scoping            ┘
        │
        ├─► 1.4 Web tuning (needs 0.2 write path + webserver-manager templates)
        ├─► 1.2 Service ops for redis/memcached/postgres (needs generic unit allowlist)
        └─► P2 redis/mysql/pg config (needs 0.2 + per-app validators)
P3 alarms ─► needs per-app metrics (P2) + notification channel
P3 version switch ─► needs manifest `versions[]` + package.install idempotency + rollback plan
```

## Code touch-points
- `crates/operation-registry/src/lib.rs`: new variants, parse/validate, `name()`; keep closed registry.
- `crates/operation-executor`: new `AllowedBinary` entries only if required (`redis-cli`, `psql` are **not** allowed today); prefer file-based config + `systemctl`.
- `crates/job-engine/src/lib.rs`: executor match arms; result payload (`OperationExecutionResult.output`) must carry file contents/logs (today `php.read_logs` abuses `summary`).
- `crates/database` + `migrations/sqlite/`: `node_software(node_id, app_id, version, state, checked_at)`, `app_config_history(node_id, app_id, backup_name, sha256, actor, created_at)`.
- `apps/control-plane/src/api/applications.rs`: reduce to thin authenticated handlers that create jobs / read stored results.
- `apps/agent`: implement the same operations through shared crates (no duplication).
- `frontend`: `services/apiClient.ts` additions, `stores/applications.ts`, `modules/software-center/*` refactor.

## External constraints
Ubuntu 24.04 package/unit names (`redis-server.service`, `memcached.service`, `postgresql@16-main`), journald access for the service user, write access limited to allowlisted config paths, and sudo/capability model for the unprivileged Control Plane (invariant: executor-only privilege).
