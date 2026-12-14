# 30 — Configuration Management Engine

- **Operations**: `ApplicationConfigWrite`, `ApplicationConfigRestore`, `ApplicationConfigValidate` in `crates/operation-registry/src/lib.rs`.
- **Safety**: `ManagedAppId` allowlist, `write_with_backup` + `restore_backup` (`crates/system-adapter/src/lib.rs`), `validate_contained_path`, automatic rollback on validation failure, audit logging (`crates/audit`).
