# Product Requirements Document (PRD) — Red Union

| Field | Value |
|---|---|
| **Product Name** | Red Union |
| **Document Version** | 1.0 (Initial Specification) |
| **Status** | Draft — awaiting owner review (Pre-Phase 0) |
| **Target Fleet Size (Initial)** | ~10 Linux VPSs (1 Master + ~9 Agents) |
| **Target OS (Initial)** | Ubuntu 22.04 LTS, Ubuntu 24.04 LTS |
| **Primary Stack** | Rust (Tokio, Axum, SQLx, SQLite WAL) + Vue 3 (TS, Vite static build) |

---

## 1. Executive Summary

**Red Union** is a self-hosted, Rust-based multi-server hosting and infrastructure control panel. It gives infrastructure operators a single, lightweight web control surface to manage native Linux hosting stacks—web servers, multiple PHP runtimes, databases, websites, domains, SSL certificates, software packages, and operational jobs—across a fleet of Linux VPSs.

Unlike heavyweight panels that require containers, external brokers, or proprietary binary mirrors, Red Union manages **native Linux services** directly via `systemd` and trusted external software repositories, with **zero central runtime dependency** for hosted websites.

---

## 2. Target Users & Problem Statement

### Target Users
- **Hosting & Agency Operators** managing 2–10+ Linux VPSs for client PHP/web workloads.
- **Systems Administrators & Developers** who want a fast, auditable, low-memory, self-hosted control panel without vendor lock-in or bloated runtimes.

### Problems Solved
1. **Fragmented multi-VPS administration**: Managing Nginx, multi-version PHP-FPM, MySQL/MariaDB, and SSL manually over SSH across multiple VPSs is error-prone and lacks auditability.
2. **Heavyweight control panels**: Many existing panels consume excessive RAM, require separate database/broker infrastructure, or introduce a central single point of failure.
3. **Unsafe remote execution**: Ad-hoc SSH scripts and `curl | bash` installers lack typed validation, least-privilege boundaries, idempotency, and audit trails.

---

## 3. Product Principles & Non-Goals

### Core Principles
1. **One panel, multiple hosting nodes** — Manage the Master and all enrolled Agent VPSs from one UI.
2. **Master is also a hosting node** — Runs the Control Plane and can host customer sites, PHP-FPM, Nginx/Apache, and databases.
3. **No separate Agent daemon on Master** — Local Master operations use the Control Plane's `local_node` adapter and restricted local executor.
4. **Agent autonomy** — Websites and databases on Agent VPSs continue running if the Master or network is unreachable.
5. **No central runtime dependency** — Customer HTTP/DB traffic never passes through the Control Plane.
6. **Lightweight by default** — Single Rust modular monolith + SQLite WAL on Master; static Vue assets served by Nginx (no Node.js production server).
7. **External software distribution** — Use official OS/vendor APT repositories and verified external releases; no self-hosted package mirror in MVP.
8. **Typed operations, not arbitrary shell** — Closed registry of validated, named operations; never expose unrestricted root shell.
9. **Least privilege and auditability** — Narrowly scoped privileged executor; full append-only audit trail.
10. **Incremental delivery** — Ship a rock-solid runtime/package MVP first, then expand to websites, backups, extra runtimes, and advanced infra.

### Explicit Non-Goals (MVP)
- Hosting a Red Union binary CDN or APT package mirror.
- Requiring Docker for native web hosting.
- Deploying PostgreSQL, Redis, or message brokers for Control Plane metadata.
- Providing an interactive root web terminal or arbitrary script runner.
- Supporting non-Ubuntu distributions before Phase 5.

---

## 4. Functional Requirements

### 4.1 Authentication, RBAC & Audit (`FR-AUTH`)
- **FR-AUTH-01**: Administrator authentication with secure session handling and rate-limited login endpoints.
- **FR-AUTH-02**: Role-Based Access Control (RBAC) enforced on every Control Plane API endpoint and operation.
- **FR-AUTH-03**: Append-only audit log recording actor, target node, operation name, sanitized parameters, software source/verification details (where applicable), timestamps, and outcome.

### 4.2 Node Registry & Agent Enrollment (`FR-NODE`)
- **FR-NODE-01**: Register the Master automatically as a local hosting node without enrolling an Agent daemon.
- **FR-NODE-02**: Generate short-lived, single-use enrollment tokens to enroll additional Agent VPSs (rate-limited endpoint).
- **FR-NODE-03**: Assign each enrolled Agent a distinct identity and revocable credentials; support credential revocation and certificate rotation rules.
- **FR-NODE-04**: Track per-node hostname, OS/release, Red Union version, capabilities, tags, last heartbeat, resource snapshots (CPU/RAM/disk/load), service status, and lifecycle state.

### 4.3 Job Engine & Dual-Path Execution (`FR-JOB`)
- **FR-JOB-01**: Model every system mutation as a typed Job with explicit state machine: `queued -> dispatched -> running -> (succeeded | failed | waiting_retry | cancelled)`.
- **FR-JOB-02**: Every Job records UUID, idempotency key, target node, operation name, validated typed parameters, actor, lifecycle timestamps (`created`, `dispatched`, `started`, `completed`), timeout, retry policy, and structured result or safe error details.
- **FR-JOB-03**: Route Master-targeted jobs through `local_node` + restricted local executor; route Agent-targeted jobs over RUAP to the target Agent. Both paths execute the **same** operation definitions from `crates/operation-registry`.
- **FR-JOB-04**: Maintain a small local SQLite job journal on each Agent for crash recovery and idempotency; reconcile uncertain jobs after network loss without blindly re-running non-idempotent operations.
- **FR-JOB-05**: Stream job progress and status updates to the Vue UI via SSE.

### 4.4 Software Center & Package Manager (`FR-PKG`)
- **FR-PKG-01**: Provide typed operations to inspect, install, update, and safely uninstall supported packages driven by declarative TOML `manifests/`.
- **FR-PKG-02**: Support official Ubuntu repositories, official vendor APT repositories (with scoped `signed-by` keyrings), and verifiable HTTPS external releases.
- **FR-PKG-03**: Check target OS release compatibility and verify signatures/checksums before installation.
- **FR-PKG-04**: Display software source and publisher trust tier (`official`, `vendor`, `community`, `custom`) in the UI before installation.
- **FR-PKG-05**: Enforce timeouts, output limits, and concurrency limits on package jobs. Advertise rollback only where a reliable rollback path exists.

### 4.5 PHP Runtime Manager (`FR-PHP`)
- **FR-PHP-01**: Install and inspect multiple PHP versions side by side on a node without binary, service, or configuration collisions.
- **FR-PHP-02**: Manage independent per-version PHP-FPM `systemd` services (status, start, stop, reload, restart).
- **FR-PHP-03**: Install/remove PHP extensions per PHP version and manage per-version configuration safely.

### 4.6 Web-Server Manager (`FR-WEB`)
- **FR-WEB-01**: Install and manage Nginx (MVP) and Apache (separate adapter) services per node.
- **FR-WEB-02**: Validate generated web-server configurations (`nginx -t`, `apache2ctl configtest`) prior to reloading.
- **FR-WEB-03**: Automatically preserve the last known-good configuration and fail the job safely if validation fails.

### 4.7 Database Manager (`FR-DB`)
- **FR-DB-01**: Install and manage MySQL or MariaDB service lifecycle on any node (PostgreSQL follows in Phase 3).
- **FR-DB-02**: Create, inspect, and safely remove local databases and database users/grants on the target node.
- **FR-DB-03**: Keep all customer database data local to the hosting node; store only metadata/references in Control Plane SQLite.

### 4.8 Website & Domain Management (`FR-SITE` — Phase 2)
- **FR-SITE-01**: Maintain website and domain inventory per node.
- **FR-SITE-02**: Provision per-site Linux system user, document root, and controlled filesystem permissions.
- **FR-SITE-03**: Generate validated Nginx/Apache virtual hosts and assign an explicit PHP version with an isolated PHP-FPM pool.
- **FR-SITE-04**: Manage SSL certificates and Let's Encrypt issuance/renewal, plus website logs and basic health checks.

### 4.9 User Interface (`FR-UI`)
- **FR-UI-01**: Implement the Red Union flat, clean **red/black/charcoal/white/neutral** design system per `docs/ui/design-system.md` (zero orange accent, zero background textures/grain).
- **FR-UI-02**: Provide unified views for Dashboard (server overview, system monitoring, active jobs, recent activity), Servers, Software Center, PHP, Web Servers, Databases, Websites (Phase 2), Monitoring, Jobs, and Settings.
- **FR-UI-03**: Deliver responsive layouts and WCAG AA contrast across all views, built as static assets served by Nginx.

---

## 5. Security Requirements (`SR`)

- **SR-01 (No Arbitrary Shell)**: Never accept raw shell commands or scripts from API/UI; never interpolate user input into shell strings; never run `curl | bash`.
- **SR-02 (Signed Protocol — RUAP)**: Use outbound authenticated HTTPS/TLS with mutual identity verification; sign sensitive control messages with **Ed25519** using canonical serialization and protocol versioning; reject expired or replayed messages.
- **SR-03 (Scoped Host Privileges)**: Funnel all privileged host mutations (both Master-local and Agent) through the narrowly scoped `crates/operation-executor` and `crates/file-manager`, never arbitrary shell.
- **SR-04 (Filesystem Safety)**: Canonicalize paths, support full Ubuntu `/` access (overridable via `RED_UNION_FILE_ROOTS`) with virtual kernel FS (`/proc`, `/sys`, `/dev`, `/run`) exclusions, critical OS root protection, ownership/permission validation, and `..`/traversal rejection.
- **SR-05 (Secret Isolation)**: Store encryption keys outside the SQLite database; redact secrets from logs, job outputs, and API error responses.
- **SR-06 (Supply-Chain Safety)**: Require HTTPS for all remote sources; use scoped `signed-by` APT keyrings (never deprecated global `apt-key`); verify signatures/checksums and record verification metadata in audit logs.
- **SR-07 (Security Verification)**: Security review, threat model (`docs/security/`), and automated negative tests (RBAC denials, malformed payloads, replay attempts, duplicate jobs, invalid manifests) are mandatory before production release.

---

## 6. Non-Functional Requirements (`NFR`)

- **NFR-PERF-01 (Lightweight Footprint)**: Control Plane + Agent binaries must remain lightweight in CPU and RAM suitable for small VPSs (~10-node fleet); SQLite uses WAL mode, `busy_timeout`, short write transactions, and aggregated monitoring snapshots.
- **NFR-REL-01 (Availability Isolation)**: Control Plane downtime or network partitions must never disrupt customer websites or databases on Agent nodes.
- **NFR-REL-02 (Crash Recovery)**: Agent restart or disconnect mid-job must reconcile cleanly via the local SQLite job journal without corrupting host state.
- **NFR-COMP-01 (OS Support)**: Full automated and integration compatibility on Ubuntu 22.04 LTS and Ubuntu 24.04 LTS (`systemd`).
- **NFR-MAINT-01 (Decoupled Contracts)**: REST (`/api/v1/`) + SSE APIs remain independent of Vue frontend implementation; Rust crates share domain logic cleanly between Master and Agent.
- **NFR-OBS-01 (Structured Observability)**: Structured `tracing` logs across Control Plane and Agent with correlation IDs (`request_id`, `job_id`, `node_id`).

---

## 7. Phased Roadmap & Release Criteria

### Phase 0 — Project Foundation
- Cargo workspace (`rust-toolchain.toml`), Vue 3 + TS + Vite static frontend, Red Union flat red/black responsive shell, Axum API skeleton, SQLite WAL migrations, `tracing`/error handling/lint/CI checks, and Master-local vs remote Agent boundary documentation.

### Phase 1 — Minimal Runtime & Package Foundation (MVP)
Deliver typed package manager, external sources + verification, multi-version PHP + PHP-FPM + extensions, Nginx + Apache adapters, MySQL/MariaDB + DB/user management, symmetric Master-local & remote Agent execution, and auditable jobs in the UI.

**Phase 1 MVP Acceptance Criteria (All Must Pass):**
1. Install and inspect supported PHP versions on a supported Ubuntu node.
2. Run more than one PHP-FPM version side by side without configuration collisions.
3. Install and manage Nginx; validate configuration before reload and preserve last known-good config on failure.
4. Install and manage MySQL or MariaDB and create/remove databases and users safely.
5. Perform the same supported operations on both the Master (via local execution, no Agent daemon) and an enrolled Agent (via remote RUAP execution).
6. Reject untrusted installer commands (`curl | bash`, arbitrary shell) and invalid package manifests.
7. Display live job progress, success, failure, and useful safe error details in the Vue UI.

### Phase 2 — Website & Domain Management
- Website/domain inventory, per-site Linux user & docroot, Nginx & Apache vhosts, per-site PHP version & isolated PHP-FPM pool, logs, health checks, SSL/Let's Encrypt automation.

### Phase 3 — Hosting Operations
- Backup/restore/retention policies, File & SFTP management, scheduled tasks/cron, PostgreSQL integration, resource quotas & per-site isolation.

### Phase 4 — Additional Runtimes & Software
- Redis & Memcached, Node.js & Python runtimes, Composer & Git deployment, third-party software catalog & custom external manifests.

### Phase 5 — Advanced Infrastructure
- Advanced monitoring & alerting, firewall & network management, storage management, optional Docker management, additional Linux distributions.

---

## 8. Risks & Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| SQLite write contention under heavy monitoring/job load | API timeouts or dropped heartbeats | Enable WAL mode + `busy_timeout`, keep write transactions short, aggregate metrics before persistence, never hold locks across network/process awaits. |
| Command or argument injection in host operations | Full root compromise on VPS | Closed typed operation registry, direct binary exec with arg arrays (no shell), strict input/path validation, dedicated security auditor review & negative tests. |
| Divergence between Master-local and remote Agent behavior | Bugs that only occur on Master or only on Agents | Share `crates/operation-registry`, `operation-executor`, and all runtime managers identically across `apps/control-plane/src/local_node` and `apps/agent`. |
| Network partition during non-idempotent job (e.g., package install / DB create) | Duplicate or corrupted host state | UUID + idempotency key per job + Agent local SQLite journal reconciliation before any retry decision. |
| Upstream external repository changes or outages | Failed package installations | Explicit OS compatibility checks, pinned repository profiles, clear source/error reporting in UI, and verification before applying changes. |
