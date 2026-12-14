# 22 — P0 Node Isolation

- **Status**: **PASS**
- **Sources**: `apps/control-plane/src/api/nodes.rs` (`resolve_target_node`), `apps/control-plane/src/api/applications.rs` (`read_agent_snapshot_status`, `ensure_node_online`), `apps/control-plane/src/api/manifests.rs` (`get_installed_software`).
- **Correction Made**: Added 120-second freshness check on `node_snapshots.recorded_at` in `read_agent_snapshot_status`; stale snapshots return `state: "stale"`, `health: "unknown"` instead of `"running"`.
- **Guarantees**: Offline Workers return `503 node_unavailable`; online Workers never fall back to Master's `systemctl`, `dpkg-query`, `/etc/*`, or `/var/log/*`.
- **Tests**: `health_nodes_and_manifests_endpoints_return_expected_payloads` (`apps/control-plane/src/app.rs`).
