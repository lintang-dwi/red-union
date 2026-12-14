# 28 — Application Discovery

- **Source**: `apps/control-plane/src/api/applications.rs` (`get_status`, `read_agent_snapshot_status`).
- **Fields**: `state`, `health`, `version` (`nginx -v` on Master), `config_available`, `error_log_available`, `access_log_available`, `discovered_at`, `data_source`, `node_id`, `execution_target`.
- **Isolation**: Offline Workers return `503 node_unavailable`; stale Worker snapshots (>120s) return `state: "stale"`.
