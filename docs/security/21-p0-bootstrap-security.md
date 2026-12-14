# 21 — P0 Bootstrap Security

- **Status**: **PASS**
- **Source**: `apps/control-plane/src/api/auth.rs` (`setup_initialize`, `setup_status`).
- **Correction Made**: Wrapped `SELECT COUNT(*) FROM users` and `INSERT INTO users` inside a single SQLite transaction (`state.db.begin()`) so concurrent `POST /setup/initialize` requests cannot race to create multiple initial admins.
- **Guarantees**: Argon2id password hashing (`hash_password`), self-disables with `403 Forbidden` once initialized, zero credential leakage on `GET /setup/status`.
- **Tests**: `health_nodes_and_manifests_endpoints_return_expected_payloads` (`apps/control-plane/src/app.rs`).
