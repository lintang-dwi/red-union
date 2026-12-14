# 23 — P0 Remote Execution

- **Status**: **PASS**
- **Sources**: `apps/control-plane/src/api/agent.rs` (`agent_heartbeat`, `pull_agent_jobs`, `report_agent_job`), `crates/protocol/src/lib.rs`, `crates/operation-executor/src/lib.rs`.
- **Guarantees**: Ed25519 signature verification + `ReplayGuard` before execution, `AllowedBinary` allowlist, explicit argument arrays (`Command::new`), idempotent job tracking.
- **Tests**: `ruap_rejects_tampered_expired_replayed_and_wrong_version_messages` (`tests/protocol/ruap_security.rs`), `duplicate_idempotency_key_returns_existing_job_without_requeueing` (`tests/recovery/idempotency_and_rollback.rs`).
