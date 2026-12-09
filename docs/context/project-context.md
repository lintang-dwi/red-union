# Red Union — Project Context

> **Status:** Architecture, specification, and foundation stage (Pre-Phase 0). No production implementation exists yet; all design decisions below are the canonical baseline for Phase 0 and Phase 1 execution.

---

## 1. Product Summary

**Red Union** is a self-hosted, Rust-based multi-server hosting and infrastructure control panel. It provides a single web interface to manage websites, domains, multiple PHP runtimes, web servers (Nginx, Apache), databases (MySQL, MariaDB, later PostgreSQL), SSL certificates, software packages, and server operations across a fleet of Linux VPSs.

- **Initial fleet target:** ~10 Linux VPSs.
- **Target operating systems (initial):** Ubuntu 22.04 LTS and Ubuntu 24.04 LTS (managed via `systemd`).
- **Hosting model:** Native Linux services installed independently on each node. Red Union manages system software—it does **not** require Docker and does **not** bundle or mirror PHP, Nginx, or database binaries.

---

## 2. System Topology & Availability Model

### Node Roles
1. **Master VPS (Control Plane + Hosting Node)**
   - Runs Nginx (serves static Vue 3 build + reverse-proxies `/api` to the Rust Control Plane).
   - Runs `apps/control-plane` (Axum modular monolith + SQLite WAL database for panel metadata).
   - Also hosts customer workloads (Nginx/Apache, PHP-FPM, MySQL/MariaDB, websites, SSL).
   - Executes its own local hosting operations through `local_node` + the restricted local executor. **Never runs a separate Agent daemon.**
2. **Additional VPSs (Agent Nodes)**
   - Each runs `apps/agent` (lightweight Rust daemon + small local SQLite job journal).
   - Establishes an **outbound** authenticated HTTPS/TLS connection to the Master Control Plane.
   - Runs its own native hosting stack (Nginx/Apache, PHP-FPM, MySQL/MariaDB, websites).

### Availability Boundaries
| Failure Scenario | Expected Behavior |
|---|---|
| Control Plane process is down | Websites and databases on connected Agent VPSs keep serving traffic normally; remote management is temporarily paused. |
| Agent loses network connectivity to Master | Agent's local web server, PHP-FPM, database, and websites keep running uninterrupted. Pending/uncertain jobs reconcile via local journal on reconnect. |
| Master VPS goes down | Control Plane and sites hosted on Master are unavailable; sites on independent Agent VPSs continue operating normally. |
| Normal customer HTTP traffic | Never routes through or depends on the Control Plane. Every node serves its own sites directly. |

---

## 3. Technology Stack & Architectural Rationale

| Layer | Technology | Rationale |
|---|---|---|
| Core Language | Rust (stable) | Memory safety, low RAM/CPU footprint, single static-like binaries, strong typing for security-critical host operations. |
| Async & HTTP | Tokio + Axum | Mature, ergonomic async ecosystem; clean middleware for auth/RBAC/tracing and native SSE support. |
| Serialization | Serde / `serde_json` / `toml` | Strongly typed API DTOs, canonical protocol payloads, and declarative software manifests. |
| Persistence (Master) | SQLx + SQLite (WAL mode) | Zero separate DB server overhead for ~10-node metadata; safe when writes are short, `busy_timeout` is set, and metrics are aggregated. Customer DBs stay on hosting nodes. |
| Persistence (Agent) | SQLite (small local journal) | Crash-safe local job state for idempotency and disconnect reconciliation. |
| Security / Crypto | TLS (mutual identity) + Ed25519 | Authenticated transport + signed, versioned, replay-resistant control messages. |
| Observability | `tracing`, `thiserror`, `anyhow` | Structured logs with request/job spans and clean library vs app error boundaries. |
| Frontend | Vue 3 + TypeScript + Vite | Static asset build served by Nginx; **no Node.js runtime in production**. |
| Frontend State / Routing | Vue Router, Pinia / TanStack Query, Lucide | Modular, maintainable SPA decoupled from Rust backend internals. |
| Styling | Custom CSS design system | Flat red/black/charcoal/neutral industrial identity with zero framework bloat or SaaS theme bleed. |

### Explicitly Deferred / Out of Scope for MVP
- PostgreSQL or Redis on Master Control Plane (revisit only if measured workload exceeds SQLite).
- Message brokers, microservices, or multi-instance Control Plane clustering.
- Self-hosted Red Union package mirror or binary CDN.
- Docker as a hosting prerequisite (optional in Phase 5).
- Unrestricted web terminal / remote root shell.

---

## 4. External Software Sources

Because initial infrastructure resources are lean, the Software Center installs from trusted external sources rather than a Red Union-hosted mirror:

1. **Official Ubuntu/Debian repositories** (`packages.ubuntu.com`) — preferred when they satisfy version needs.
2. **Official upstream/vendor APT repositories** with scoped `signed-by` keyrings:
   - PHP multi-version: `packages.sury.org/php/` (or OS-compatible upstream)
   - Nginx: `nginx.org/en/linux_packages.html`
   - MySQL: `dev.mysql.com/downloads/repo/apt/`
   - MariaDB: `mariadb.org/download/`
   - PostgreSQL (Phase 3): `postgresql.org/download/linux/ubuntu/`
3. **Official signed releases** (GitHub/GitLab releases) or verifiable HTTPS archives.

Every source is classified as `official`, `vendor`, `community`, or `custom`, verified via HTTPS + signatures/checksums, and checked for OS compatibility before install.

---

## 5. Domain Glossary

- **Control Plane (`apps/control-plane`)**: Central Rust Axum server on Master managing auth/RBAC, node registry, jobs, metadata, audit logs, and Master-local execution.
- **Red Union Agent (`apps/agent`)**: Lightweight Rust daemon on additional VPSs that connects outbound to Master, reports telemetry, and executes signed jobs.
- **Local-Node Adapter (`local_node`)**: Control Plane module that runs the exact same typed operations locally on the Master without installing an Agent daemon.
- **RUAP (Red Union Agent Protocol)**: Versioned, canonically serialized, Ed25519-signed protocol over authenticated TLS between Control Plane and Agents.
- **Operation Registry (`crates/operation-registry`)**: Closed catalog of named, strongly typed host operations with validated parameter schemas.
- **Restricted Executor (`crates/operation-executor`)**: Privileged execution layer that runs allowlisted operations with strict path/argument boundaries, timeouts, and output caps—never arbitrary shell strings.
- **Job**: Stateful, auditable unit of work (`queued -> dispatched -> running -> succeeded | failed | waiting_retry | cancelled`) with UUID and idempotency key.
- **Manifest (`manifests/`)**: Declarative TOML file describing software package metadata, source profile, packages, and service name. Never an executable script.
- **Software Center**: UI and backend workflow for browsing, inspecting trust/source metadata, installing, updating, and safely removing supported packages across nodes.

---

## 6. Target Workspace Layout (Incremental)

Crates and modules are created only as their milestone starts:
- **Applications:** `apps/control-plane`, `apps/agent`
- **Reusable Crates:** `core`, `protocol`, `auth`, `security`, `database`, `job-engine`, `operation-registry`, `operation-executor`, `package-manager`, `php-manager`, `webserver-manager`, `database-manager`, `monitoring`, `system-adapter`, `provisioning`, `audit`
- **Frontend:** `frontend/` (Vue 3 + TS + Vite static build)
- **Operational Assets:** `manifests/`, `migrations/sqlite/`, `config/`, `packaging/systemd/`, `docs/`, `tests/`

---

## 7. Roadmap & Current Phase

- **Phase 0 — Project foundation** *(Next up)*: Cargo workspace, Vue 3 + flat red/black shell, Axum skeleton, SQLite WAL migrations, tracing/lint/CI, execution boundary docs.
- **Phase 1 — Minimal runtime & package foundation (MVP)**: Typed package manager, external sources + verification, multi-version PHP + PHP-FPM, Nginx (+ Apache adapter), MySQL/MariaDB + DB/user ops, symmetric Master-local & remote Agent execution, auditable jobs in UI.
- **Phase 2 — Website & domain management**: Per-site Linux user, docroot, Nginx/Apache vhosts, isolated PHP-FPM pools, logs, Let's Encrypt SSL.
- **Phase 3 — Hosting operations**: Backups/retention, SFTP/file manager, cron, PostgreSQL, quotas.
- **Phase 4 — Additional runtimes**: Redis/Memcached, Node.js, Python, Composer/Git deploy, custom manifests.
- **Phase 5 — Advanced infrastructure**: Alerting, firewall/network, storage, optional Docker, additional Linux distros.

---

## 8. Inspiration & Boundaries

Reference projects inform architecture and workflows but must **never** be copied wholesale:
- **Josjis** (`mroyyan/josjis`): Compact server-management UX and multi-server panel workflow inspiration.
- **DockPanel** (`ovexro/dockpanel`): Multi-server hosting and infrastructure feature scope reference.
- **Hyperion** (`nechodom/hyperion`): Rust control-plane/worker architecture, SQLite usage, and signed remote operations reference.
