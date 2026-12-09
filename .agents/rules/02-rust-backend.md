---
trigger: always_on
description: Rust backend coding standards, crate conventions, database usage, and verification gates.
---

# Rust Backend Rules — Red Union

## 1. Toolchain & Core Dependencies

- **Language**: Rust stable (pinned via `rust-toolchain.toml`).
- **Async runtime**: `tokio`.
- **HTTP server**: `axum`.
- **Serialization**: `serde` / `serde_json` (and `toml` for manifests).
- **Database**: `sqlx` with SQLite (`WAL` mode + `busy_timeout`).
- **Observability**: `tracing` (structured fields, spans per request/job).
- **Error handling**: `thiserror` for typed library/domain errors in `crates/`; `anyhow` only at application boundaries (`apps/control-plane`, `apps/agent`).
- **Cryptography**: `ed25519-dalek` / audited RustCrypto crates for signing and identity; never roll custom crypto.

## 2. Error Handling & Safety

1. **No panics in production paths**: Avoid `.unwrap()` and `.expect()` outside of tests. Propagate errors with `?` and contextual typed variants.
2. **Bounded operations**: Every external process execution, HTTP request, and database transaction must have an explicit timeout.
3. **Structured logging**: Use `tracing::info!`, `warn!`, `error!` with structured key-value fields (`job_id`, `node_id`, `operation`, `actor`). Never use `println!` in production code.

## 3. SQLite & Migration Standards

1. **Forward migrations**: All schema changes live in `migrations/sqlite/` with sequential timestamps/numbers.
2. **WAL & pragmas**: Enable `PRAGMA journal_mode = WAL;`, `PRAGMA foreign_keys = ON;`, and `PRAGMA busy_timeout = 5000;` on connection initialization.
3. **Short write transactions**: Never hold an open SQLite write transaction while awaiting network I/O, Agent responses, or subprocess execution.
4. **Parameterized queries**: Always use bound parameters via `sqlx`; never interpolate values into SQL strings.

## 4. API & Protocol Contracts

1. **Backend-agnostic REST**: Design Control Plane HTTP APIs (`/api/v1/...`) cleanly with versioned, typed JSON DTOs independent of Vue internals.
2. **SSE for live updates**: Use Server-Sent Events (SSE) for job progress and live status updates. Reserve WebSockets strictly for features requiring bidirectional streaming.
3. **Versioned RUAP**: Every Agent protocol message includes an explicit protocol version, timestamp, nonce/idempotency key, and canonical serialization format.

## 5. Verification Gates

Before considering any Rust change complete, run and pass:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

For security-sensitive or job-engine changes, also add unit/integration tests covering:
- Authorization/RBAC denial paths
- Malformed or invalid operation parameters
- Replay/expired message rejection
- Duplicate job idempotency and disconnect recovery
