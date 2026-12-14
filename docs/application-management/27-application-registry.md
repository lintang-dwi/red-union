# 27 — Application Registry

- **Source**: `crates/operation-registry/src/lib.rs` (`ManagedAppId`), `apps/control-plane/src/api/applications.rs` (`capabilities_for`, `systemd_unit_for`, `allowlisted_log_path`).
- **Contract**: Authoritative backend capability descriptors (`GET /api/v1/applications/{id}/capabilities`); frontend `ServiceManageModal.vue` renders tabs dynamically from backend capabilities.
