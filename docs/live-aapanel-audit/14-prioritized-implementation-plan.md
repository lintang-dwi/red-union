# 14 — Prioritized Implementation Plan

1. **P0 — Security & Centralization**: Add `AuthUser` + RBAC to `/applications/*`, `/software/installed`, `/monitoring`, `GET /nodes`; migrate remaining raw `fetch()` calls to `controlPlaneApi`.
2. **P1 — Node-Scoped App Ops**: Route `app.status`, `app.read_config`, `app.write_config`, `app.read_logs` through `TypedOperation` + `Job Engine` with `node_id`.
3. **P1 — Service & Optimization Parity**: Add `service.manage` for Redis/Memcached/PostgreSQL and real atomic config writers for Nginx/Redis optimization.
4. **P2 — App-Specific**: Redis RDB/AOF persistence, MySQL status/slow-log/port, PHP slow-log/phpinfo/FPM profile, Software Center v2 (categories, search, version selector).
5. **P3 — Advanced**: Version switching, alarm rules, systemd watchdog drop-ins.
