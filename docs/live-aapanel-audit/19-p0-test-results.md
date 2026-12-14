# 19 — P0 Test Results

All checks below were executed after the final edit.

## Backend (`cargo`)
- `cargo fmt --all -- --check`: **PASS** (`exit code 0`)
- `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (`exit code 0`; 1 pre-existing Cargo manifest warning about unused workspace dependency `tar`)
- `cargo test --workspace`: **PASS** (`exit code 0`)
  - Includes updated `crates/auth` RBAC tests (`rbac_enforces_role_boundaries` for `ReadApplications` & `ManageApplicationConfig`)
  - Includes new `crates/operation-registry` test `validates_application_config_operations_and_rejects_traversal`
  - Includes expanded `apps/control-plane` test `health_nodes_and_manifests_endpoints_return_expected_payloads` covering `401` on all private routes, `Viewer` `403` on application config read/write vs `200` on status, `503` on offline Worker, `503` cross-node protection on online Worker config reads, `404` on unknown `node_id`, and `401` on unauthenticated `POST /jobs`
  - All integration suites (`phase1_mvp`, `phase2_websites`, `phase3_hosting_ops`, `phase4_runtimes`, `phase5_infra`, `hyperion_parity`, `ruap_security`, `idempotency_and_rollback`) passed.

## Frontend (`npm`)
- `npm run test` (`vitest run`): **PASS — 1 file, 7 passed (7)** (`src/services/apiClient.test.ts` testing JSON success, `204 No Content`, non-JSON `403`, JSON `503 node_unavailable`, `401` unauthorized callback, `encodeURIComponent` + `URLSearchParams` + `Authorization` + `AbortSignal`, `AbortError`, SSE chunk fragmentation/malformed JSON/`close()`)
- `npm run typecheck` (`vue-tsc -b --noEmit`): **PASS** (`exit code 0`)
- `npm run build` (`vite build`): **PASS** (`exit code 0`, 1,625 modules transformed)

## Limitations
- Tests ran on Windows (`x86_64-pc-windows-msvc`); live execution of `systemctl`, `dpkg-query`, `journalctl`, `nginx -t`, `apache2ctl`, and remote Agent RUAP on Ubuntu 22.04/24.04 VPS remains **Not yet verified on live VPS**.
