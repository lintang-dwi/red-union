---
trigger: always_on
description: Security, privilege boundary, execution safety, and package installer rules for Red Union.
---

# Security & Execution Rules — Red Union

Security is foundational and must be built alongside the first operational modules, never deferred as an afterthought.

## 1. Zero Arbitrary Shell Execution

1. **Closed operation registry**: Every host action must be a named, strongly typed operation registered in `crates/operation-registry` with strict parameter validation.
2. **No shell interpolation**: Never construct shell commands by interpolating user-controlled strings (`sh -c "..."`, `format!("... {}", input)`). Invoke OS binaries directly with explicit argument arrays (`Command::new(bin).args([...])`).
3. **No arbitrary shell API**: The Control Plane API and Vue UI must never expose an unrestricted remote root shell or accept raw shell scripts.
4. **No `curl | bash`**: Never execute piped remote installer scripts as root from the UI, API, or manifests.

## 2. Privilege Boundaries & Isolation

1. **Least privilege**: Keep `apps/control-plane` unprivileged wherever possible. Delegate privileged system mutations to `crates/operation-executor` (narrowly scoped, allowlisted operations).
2. **Symmetric restriction on Master**: Apply the same restricted local executor boundaries to Master-local operations as remote Agent operations, without running a separate Agent daemon.
3. **Filesystem boundaries**: Validate and canonicalize all target paths. Enforce allowlisted directory roots, prevent path traversal (`..`, symlink escapes), and verify ownership/permissions before mutations.
4. **Config validation before reload**: Web server (Nginx/Apache) and PHP-FPM changes must validate configuration (`nginx -t`, `php-fpm -t`, etc.) before reloading services and preserve the last known-good configuration on failure.
5. **Per-site isolation (Phase 2+)**: Each website must run under its own Linux system user, isolated document root, and dedicated PHP-FPM pool.

## 3. Agent Identity, Transport & Protocol (RUAP)

1. **Enrollment**: Use short-lived, single-use enrollment tokens for new Agents. Rate-limit authentication and enrollment endpoints.
2. **Distinct revocable identity**: Every enrolled Agent has its own unique identity and revocable credentials.
3. **Authenticated TLS**: All Agent-to-Master communication uses outbound HTTPS/TLS with mutual identity verification and defined certificate rotation rules.
4. **Signed control messages**: Sign sensitive control messages and job payloads with **Ed25519**. Reject expired, malformed, or replayed messages (enforce nonces/timestamps and canonical serialization with protocol versioning).

## 4. Access Control, Secrets & Auditability

1. **RBAC everywhere**: Enforce Role-Based Access Control on every Control Plane endpoint and operation.
2. **Secret storage**: Never store encryption keys inside the SQLite database. Never log secrets, passwords, tokens, or private keys.
3. **Append-only audit trail**: Record actor, target node, operation name, sanitized parameters, timestamp, verification details (for packages), and outcome in `crates/audit` for every privileged or state-changing action.
4. **Safe error reporting**: Return structured, actionable, non-leaking error details to the UI. Never expose raw stack traces, internal credentials, or sensitive host paths in public API responses.

## 5. Package & Software Source Safety

1. **HTTPS only**: All remote software repositories and release URLs must use HTTPS.
2. **Scoped APT keyrings**: Verify APT repository signatures using repository-specific keyrings with `signed-by`. Never use deprecated `apt-key` or global trust stores.
3. **Integrity verification**: Verify package signatures or published checksums where available. Treat checksums as integrity checks only—source publisher trust must still be explicitly classified (`official`, `vendor`, `community`, `custom`).
4. **Resource limits**: Apply explicit timeouts, output size limits, and concurrency limits to all installation and system jobs.
