# 20 — P0 Filesystem Security

- **Status**: **PASS**
- **Sources**: `crates/operation-registry/src/lib.rs` (`ManagedAppId`, `ApplicationConfigWrite`, `ApplicationConfigRestore`), `crates/system-adapter/src/lib.rs` (`write_with_backup`, `restore_backup`), `crates/security/src/lib.rs` (`validate_contained_path`).
- **Guarantees Verified**:
  1. Frontend cannot supply arbitrary paths (`ManagedAppId::parse` maps only allowlisted IDs to fixed `/etc/...` paths).
  2. Path traversal & symlink escapes rejected (`validate_contained_path`, `ApplicationConfigRestore` rejects `..`, `/`, `\`, and mismatched prefixes).
  3. Atomic temp-write + rename (`write_with_backup`) + automatic rollback on validation failure (`restore_backup`).
- **Tests**: `validates_application_config_operations_and_rejects_traversal`, `path_containment_rejects_traversal_and_outside_roots`, `write_with_backup_and_restore_preserves_last_known_good`.
