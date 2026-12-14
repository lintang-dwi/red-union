# 26 — Application Engine Audit (Phase 0)

- **Existing Implementation**: `crates/operation-registry/src/lib.rs` (`ManagedAppId`, `ApplicationConfigWrite`, `ApplicationConfigRestore`, `ApplicationConfigValidate`, `WebServerManageService`), `crates/job-engine/src/lib.rs`, `crates/system-adapter/src/lib.rs` (`write_with_backup`, `restore_backup`), `apps/control-plane/src/api/applications.rs`, `frontend/src/modules/software-center/ServiceManageModal.vue`.
- **Gaps Identified for P1**:
  1. `ApplicationStatusResponse` lacks `version`, `config_available`, `error_log_available`, `access_log_available`, and `discovered_at`.
  2. `ServiceManageModal.vue` does not fetch `GET /api/v1/applications/{id}/capabilities` and still renders `Optimization` / `Persistence` tabs even when `capabilities.optimization == false`.
- **Plan**: Extend `ApplicationStatusResponse` with Nginx version & file-availability discovery, add `getApplicationCapabilities` to `controlPlaneApi`, and drive `ServiceManageModal.vue` tabs dynamically from backend capabilities.
