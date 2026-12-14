# 13 — Backend Implementation Gap

1. **Auth & Node Scoping on `/applications/*` and `/software/installed`**: Add `AuthUser` + `Permission` + `node_id` routing (Master `local_node` vs Agent RUAP).
2. **Missing `TypedOperation`s**: Generic `service.manage` (for `redis-server`, `memcached`, `postgresql`), `app.apply_optimization` (Nginx/Redis/MySQL), `redis.set_persistence`, `app.load_status`.
3. **Job Result Payload**: Return structured config/log/status data in `OperationExecutionResult.output` rather than overloaded `summary` strings.
