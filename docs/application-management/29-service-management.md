# 29 — Service Management Engine

- **Operations**: `WebServerManageService`, `DatabaseEngineManageService`, `PhpManageService` in `crates/operation-registry/src/lib.rs` with `ServiceAction::{Status, Start, Stop, Reload, Restart, Enable, Disable}`.
- **Execution**: `crates/job-engine/src/lib.rs` -> `AllowedBinary::Systemctl` (explicit argument arrays, Master `local_node` or remote Agent RUAP).
