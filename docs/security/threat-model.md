# Red Union — Security Threat Model & Key Rotation Guide

## 1. Trust Boundaries

1. **Browser / Operator <-> Nginx <-> Control Plane (`apps/control-plane`)**
   - Authenticated via Argon2id login (`POST /api/v1/auth/login`) and SHA-256-hashed bearer session tokens.
   - Rate-limited on login and Agent enrollment endpoints (`crates/auth::RateLimiter`).
   - Every mutating endpoint enforces RBAC (`Admin`, `Operator`, `Viewer`) and writes an append-only sanitized audit event (`crates/audit`).
2. **Control Plane <-> Remote Agent (`apps/agent`) over RUAP v1**
   - Outbound HTTPS/TLS from Agent to Master.
   - Single-use, short-lived enrollment tokens (`ru_enr_*`, stored as SHA-256 digests).
   - Every heartbeat, dispatched job, and job report is wrapped in `SignedRuapMessage<T>` with `RUAP_PROTOCOL_VERSION = 1`, UTC timestamp, UUID nonce, and Ed25519 signature (`crates/security`, `crates/protocol`).
   - `ReplayGuard` rejects expired timestamps and replayed nonces.
3. **Operation Registry <-> Restricted Executor (`crates/operation-registry`, `crates/operation-executor`)**
   - Closed `TypedOperation` enum; unknown operations or invalid parameters are rejected before execution.
   - Direct binary invocation (`Command::new(bin).args([...])`) with allowlisted `AllowedBinary` paths, explicit timeouts, and 256 KiB output caps.
   - Zero shell interpolation (`sh -c`) and zero `curl | bash`.
   - Filesystem operations support full Ubuntu host access (`/` plus Ubuntu shortcut roots, configurable via `RED_UNION_FILE_ROOTS`) on both Master and Agent with canonicalization, `..`/NUL rejection, virtual kernel FS (`/proc`, `/sys`, `/dev`, `/run`) walk/read guards, and critical OS root deletion protection; service config edits preserve last-known-good configs on validation failure (`nginx -t`, `apache2ctl configtest`, `php-fpm -t`).

## 2. Key & Credential Rotation

- **User Sessions**: Expire after 12 hours; users can re-authenticate to rotate bearer tokens.
- **Agent Revocation**: `POST /api/v1/nodes/{node_id}/revoke` (Admin only) marks `agent_credentials.revoked_at` and sets the node `offline`, immediately rejecting future RUAP heartbeats and job reports.
- **Re-enrolling an Agent**: Revoke the old credential, issue a new single-use enrollment token (`POST /api/v1/enrollment-tokens`), and restart `red-union-agent` with the new token.

## 3. Pre-Production Checklist

- Terminate TLS (HTTPS) on Nginx in front of `apps/control-plane` (e.g., via Let's Encrypt).
- Set a strong `RED_UNION_BOOTSTRAP_ADMIN_PASSWORD` and `RED_UNION_CORS_ORIGIN` in `/etc/red-union/control-plane.env`.
- Keep `/etc/red-union/*.env` readable only by root / `red-union` (`chmod 0600`).
