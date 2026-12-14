# 31 — Log Management

- **Endpoint**: `GET /api/v1/applications/{id}/logs?node_id=...&type=...&q=...` (`apps/control-plane/src/api/applications.rs`).
- **Boundaries**: `Permission::ManageApplicationConfig`, `ManagedAppId` allowlist, bounded `tail -n 100` / `journalctl -u <unit> -n 100`, no unrestricted `/var/log` access.
