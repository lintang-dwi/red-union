# 16 — P0 Security Implementation

## 1. Verified Security Findings (Before P0)
- Verified `apps/control-plane/src/app.rs` and `apps/control-plane/src/api/mod.rs`: no router-level authentication middleware is installed; authorization relies exclusively on `AuthUser` per handler.
- All 8 routes under `/api/v1/applications/*` (`applications.rs`), `/api/v1/software/installed` (`manifests.rs`), `/api/v1/monitoring` (`monitoring.rs`), `/api/v1/nodes` + `/api/v1/nodes/{node_id}/capabilities` (`nodes.rs`), `/api/v1/manifests`, `/api/v1/jobs` GET, `/api/v1/websites` GET, and `/api/v1/dns/*` GET had **zero authentication**.
- `PUT /api/v1/applications/{id}/config` and `POST /api/v1/applications/{id}/config/restore` previously mutated host configs directly via `tokio::fs` without RBAC, `TypedOperation`, job tracking, `node_id` scoping, or `crates/audit` records.

## 2. Full Security Matrix (After P0)

| Endpoint Group | Authentication | RBAC Permission | Node Scope | Audit | Result |
|---|---|---|---|---|---|
| `GET /health`, `GET /setup/status` | Public (bootstrap) | None | Control Plane | — | Intentional public bootstrap |
| `POST /setup/initialize` | Self-disables (`403` once user exists) | First Admin creation | Control Plane | `auth.login` | Protected after setup |
| `POST /auth/login` | Public (Argon2 + `RateLimiter`) | — | Control Plane | `auth.login` | Rate-limited |
| `POST /agent/enroll` | Single-use enrollment token + `RateLimiter` | — | Agent node | `agent.enroll` | Protected |
| `/agent/heartbeat`, `/agent/jobs/*` | Ed25519 RUAP signature + `ReplayGuard` | Agent identity DB check | Target `node_id` | — | Cryptographically protected |
| `GET /nodes`, `/nodes/{id}/capabilities`, `/jobs`, `/manifests`, `/websites`, `/dns/*`, `/monitoring` | `AuthUser` (`401`) | `Permission::ReadFleet` (`403`) | Fleet / `node_id` | — | Secured |
| `GET /software/installed`, `/applications`, `/applications/{id}/{capabilities,status,health}` | `AuthUser` (`401`) | `Permission::ReadApplications` (`403`) | `node_id` (Master or Agent snapshot) | — | Secured & node-scoped |
| `GET /applications/{id}/{config,logs,config/history}` | `AuthUser` (`401`) | `Permission::ManageApplicationConfig` (`403` for `Viewer`) | `node_id` (Master only; `503` on Agent) | — | Secured against Viewer leakage & Worker substitution |
| `PUT /applications/{id}/config`, `POST /applications/{id}/config/{validate,restore}` | `AuthUser` (`401`) | `Permission::ManageApplicationConfig` (`403` for `Viewer`) | `node_id` (Master local or Agent job) | `red_union_audit::record_event` | Typed (`ApplicationConfig*`) + Job-tracked + Audited |

## 3. RBAC Changes (`crates/auth/src/lib.rs`)
- Added `Permission::ReadApplications` (granted to `Admin`, `Operator`, `Viewer`) and `Permission::ManageApplicationConfig` (granted to `Admin`, `Operator`; denied to `Viewer`).
- `capabilities_for()` in `applications.rs` was corrected to disable unimplemented `alarm`, `watchdog`, and `port_management` flags and enable `config_rollback` where backed by `restore_config`.
