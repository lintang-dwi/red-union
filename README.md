# Red Union

**Red Union** is a self-hosted, Rust-based multi-server hosting and infrastructure control panel. It provides one interface to manage websites, domains, PHP runtimes, web servers, databases, certificates, and server operations across a fleet of Linux VPSs.

The initial target is a lightweight deployment for a fleet of approximately 10 VPSs. Every node can host customer workloads. The Master has the additional responsibility of running the central Control Plane; additional VPSs run a lightweight Red Union Agent.

> **Project status:** Architecture and initial product specification. This README describes the intended design and roadmap; it does not claim that the listed features are already implemented or production-ready.

---

## Contents

- [Vision](#vision)
- [Product principles](#product-principles)
- [Architecture](#architecture)
- [Technology stack](#technology-stack)
- [Repository structure](#repository-structure)
- [Core modules](#core-modules)
- [Software sources and package management](#software-sources-and-package-management)
- [Security model](#security-model)
- [Native hosting model](#native-hosting-model)
- [User interface direction](#user-interface-direction)
- [Development roadmap](#development-roadmap)
- [Development setup](#development-setup)
- [References and inspiration](#references-and-inspiration)
- [License](#license)

## Vision

Red Union aims to provide a unified control surface for multiple Linux hosting nodes.

### Initial hosting scope

- Nginx and Apache web-server management
- Multiple PHP versions with independent PHP-FPM services and pools
- MySQL and MariaDB management; PostgreSQL can follow in a later increment
- Website, domain, virtual-host, and database management
- SSL certificate management and Let's Encrypt automation
- Server inventory, resource monitoring, service status, and operational jobs
- External software sources and package installation management

### Later capabilities

- Redis and Memcached
- Node.js and Python runtimes
- Git-based deployment and release history
- Backup, restore, and retention policies
- File and SFTP/FTP management
- Scheduled tasks, firewall management, and advanced monitoring
- Optional Docker integration; Docker is not required for native hosting

The initial hosting model uses **native Linux services**. Red Union manages installed system software; it does not bundle or mirror PHP, Nginx, database engines, or third-party binaries in its own distribution.

## Product principles

1. **One panel, multiple hosting nodes** — the same Red Union interface manages the Master and all enrolled Agent VPSs.
2. **Master is also a hosting node** — it runs the Control Plane and can host websites, PHP-FPM, web servers, databases, SSL, and other supported services.
3. **No separate Agent daemon on Master** — local hosting operations are executed through the Control Plane's local-node integration and restricted local executor. Do not install or run the remote Agent service on the Master.
4. **Agent autonomy** — additional VPSs run their own hosting stack. Websites and databases on an Agent continue operating if the Master or its network connection is unavailable.
5. **No central runtime dependency** — website requests do not pass through the Control Plane. Each node serves its own sites and databases locally.
6. **Lightweight by default** — avoid unnecessary databases, brokers, containers, background daemons, and microservices.
7. **External software distribution** — initially use official OS/vendor repositories and verified external package/release URLs. Do not operate a Red Union package mirror or binary CDN in the MVP.
8. **Typed operations, not arbitrary shell** — the UI requests named operations with validated parameters; it must never expose unrestricted root shell access.
9. **Least privilege and auditability** — privileged work goes through a narrowly scoped executor; operations record actor, target, result, and timestamps.
10. **Incremental implementation** — build the minimal hosting foundation first, then add optional services in separate milestones.

## Architecture

### Topology

```text
                         Red Union Master VPS
┌────────────────────────────────────────────────────────────────────┐
│  Nginx                                                              │
│   ├── Serves Vue static build                                       │
│   └── Reverse-proxies /api to Rust Control Plane                    │
│                                                                    │
│  Rust Control Plane (Axum)                                          │
│   ├── Authentication / RBAC                                        │
│   ├── Server registry / inventory                                  │
│   ├── Job queue / dispatcher / audit                               │
│   ├── Software source and package metadata                         │
│   ├── SQLite (panel metadata)                                      │
│   └── Local-node operations (NO separate Agent daemon)             │
│                                                                    │
│  Master hosting runtime                                            │
│   ├── Nginx or Apache                                               │
│   ├── PHP-FPM versions                                              │
│   ├── MySQL / MariaDB (and later PostgreSQL)                        │
│   └── Websites, customer data, SSL, optional services               │
└──────────────────────────────┬─────────────────────────────────────┘
                               │ outbound HTTPS / signed jobs
                 ┌─────────────┴─────────────┐
                 ▼                           ▼
┌───────────────────────────┐   ┌───────────────────────────┐
│ Additional VPS / Agent 01 │   │ Additional VPS / Agent 02 │
│ Rust Red Union Agent      │   │ Rust Red Union Agent      │
│ Local operation executor │   │ Local operation executor │
│ Nginx / Apache            │   │ Nginx / Apache            │
│ PHP-FPM / databases       │   │ PHP-FPM / databases       │
│ Websites and customer data│   │ Websites and customer data│
└───────────────────────────┘   └───────────────────────────┘
```

The Master is both the central management server and a normal hosting node. It does not need a second Agent process to manage its own local services. The Control Plane invokes the same domain operations through a local-node adapter; privileged actions are delegated to a restricted local executor rather than arbitrary shell commands.

Each additional VPS runs one Red Union Agent. The Agent receives authorized jobs, performs operations on its own node, and reports results to the Master.

### Control Plane on Master

The Control Plane is responsible for:

- Administrator authentication, sessions, authorization, and RBAC
- Server enrollment, identity, capabilities, and inventory
- Job creation, dispatch, acknowledgement, status, and results
- Software source definitions and package metadata
- Hosting metadata: websites, domains, runtime assignments, and database references
- Monitoring snapshots and dashboard aggregation
- Audit events and operational history
- Local hosting operations on the Master through the local-node integration

The Control Plane is a Rust modular monolith for the initial release. API handling and job dispatch should run in the same application process unless measured workload later justifies separation.

### Agent on additional VPSs

Each additional VPS runs a Rust Agent that:

- Establishes an outbound authenticated connection to the Control Plane
- Reports heartbeat, capabilities, resource metrics, and service status
- Polls for or receives authorized jobs
- Validates job identity, expiry, operation name, and typed parameters
- Executes operations through a closed local operation registry
- Keeps a small local job journal for recovery and idempotency
- Returns structured results and safe error information

The Agent must not expose an unrestricted remote shell through the dashboard. Hosting services must continue serving existing sites while the Agent is disconnected from the Master.

### Availability boundaries

- If the Control Plane is unavailable, websites and databases on connected Agent VPSs continue operating. Their remote management is temporarily unavailable.
- If an Agent loses its connection to the Master, its local web server, PHP-FPM, database, and websites continue operating.
- If the Master VPS itself is unavailable, the Control Plane and websites hosted on the Master are unavailable; websites hosted on independent Agent VPSs should continue operating.
- Normal website traffic must never depend on a request passing through the Control Plane.

## Technology stack

| Area | Initial choice |
|---|---|
| Main language | Rust stable |
| Async runtime | Tokio |
| HTTP API | Axum |
| Serialization | Serde / serde_json |
| Database access | SQLx |
| Control Plane database | SQLite with WAL mode |
| Agent local journal | SQLite (small local journal) |
| Logging / tracing | tracing |
| Error handling | thiserror / anyhow |
| Agent transport | HTTPS/TLS; mutual identity verification |
| Message signatures | Ed25519 for signed control messages |
| Frontend | Vue 3 + TypeScript |
| Frontend build | Vite static build |
| Frontend routing | Vue Router |
| Server state / API cache | Pinia and/or TanStack Query for Vue, selected during implementation |
| Styling | Custom CSS design system; flat red/black/neutral palette |
| Charts | Lightweight chart library, selected when monitoring UI is implemented |
| Linux service management | systemd |
| Initial OS targets | Ubuntu 22.04 LTS and Ubuntu 24.04 LTS |

### Frontend deployment

Vue is compiled into static HTML, CSS, and JavaScript assets. In production, Nginx serves those assets and reverse-proxies API requests to the Rust Control Plane. A Node.js development/build toolchain is needed during frontend development and CI, but **a Node.js server runtime is not required in production** for the static frontend.

### Why SQLite on Master

SQLite avoids operating a separate database server solely for Red Union metadata. It is suitable for the initial fleet and workload when writes are short, transactions are controlled, WAL mode and a busy timeout are configured, and monitoring data is aggregated rather than written at unnecessarily high frequency.

SQLite stores Red Union metadata, not customer website databases. Customer databases run on the hosting node where they are provisioned (for example, MySQL or MariaDB on the Master or an Agent VPS).

If future concurrency, multi-instance Control Plane deployment, or write throughput exceeds SQLite's practical limits, the persistence layer can be evaluated for migration. Do not introduce PostgreSQL or Redis into the initial Master stack without a demonstrated requirement.

## Repository structure

The repository is a Cargo workspace. Executable applications are separated from reusable Rust crates, while the Vue frontend is a static-build project. The structure below is a target layout; create modules as milestones are implemented rather than generating empty placeholders for every future feature.

```text
red-union/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── README.md
├── LICENSE
├── .gitignore
├── .env.example
├── AGENTS.md                 # Agent handbook
├── .agents/
│   ├── rules/                # Always-on project rules
│   └── agents/               # Specialized agent role definitions
│
├── apps/
│   ├── control-plane/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs
│   │       ├── app.rs
│   │       ├── config.rs
│   │       ├── api/
│   │       ├── jobs/
│   │       └── local_node/
│   └── agent/
│       ├── Cargo.toml
│       └── src/
│           ├── main.rs
│           ├── config.rs
│           ├── enrollment.rs
│           ├── heartbeat.rs
│           └── runner.rs
│
├── crates/
│   ├── core/                 # Shared domain types and business rules
│   ├── protocol/             # Versioned Agent protocol and schemas
│   ├── auth/                 # Authentication, sessions, RBAC
│   ├── security/             # Signatures, identity, key handling
│   ├── database/             # SQLite repositories and migrations
│   ├── job-engine/           # Job lifecycle, dispatch, retry, locking
│   ├── operation-registry/   # Typed, allowlisted operations
│   ├── operation-executor/   # Restricted privileged execution
│   ├── package-manager/      # External sources and package workflows
│   ├── php-manager/          # PHP versions, FPM pools, extensions
│   ├── webserver-manager/    # Nginx / Apache adapters
│   ├── database-manager/    # MySQL / MariaDB adapters; PostgreSQL later
│   ├── monitoring/           # Metrics collection and aggregation
│   ├── system-adapter/       # systemd, OS, filesystem, network adapters
│   ├── provisioning/         # Hosting and runtime provisioning workflows
│   └── audit/                # Append-only audit events
│
├── frontend/
│   ├── package.json
│   ├── index.html
│   ├── vite.config.ts
│   └── src/
│       ├── app/
│       ├── components/
│       │   ├── ui/
│       │   ├── layout/
│       │   ├── navigation/
│       │   └── data-table/
│       ├── design-system/
│       │   ├── tokens.css
│       │   ├── typography.css
│       │   └── components.css
│       ├── modules/
│       │   ├── dashboard/
│       │   ├── servers/
│       │   ├── software-center/
│       │   ├── php/
│       │   ├── webservers/
│       │   ├── databases/
│       │   ├── websites/       # Later milestone
│       │   ├── monitoring/
│       │   ├── jobs/
│       │   └── settings/
│       ├── router/
│       ├── stores/
│       ├── services/
│       ├── types/
│       └── styles/
│
├── manifests/
│   ├── php/
│   ├── webservers/
│   └── databases/
├── migrations/
│   └── sqlite/
├── config/
├── packaging/
│   ├── systemd/
│   └── scripts/
├── docs/
│   ├── context/              # Project context for contributors and agents
│   ├── prd/                  # Product requirements document
│   ├── architecture/
│   ├── security/
│   ├── protocol/
│   ├── api/
│   ├── development/
│   └── ui/                   # Design system specification
└── tests/
    ├── integration/
    ├── protocol/
    └── recovery/
```

### Structure rules

- `apps/control-plane` is the only central application and runs on the Master.
- `apps/agent` is deployed only to additional managed VPSs, not to the Master.
- `crates/` contains reusable domain logic and system adapters; avoid duplicating operation behavior between Master-local execution and remote Agent execution.
- `frontend/` is a Vue static application. It does not run as a Node.js production service.
- `manifests/` contains declarative package and runtime definitions, not arbitrary shell scripts supplied by the browser.
- `migrations/sqlite/` contains Control Plane schema migrations.
- `docs/` records project context, product requirements, architecture decisions, protocol contracts, security assumptions, UI design rules, and operational procedures.
- `AGENTS.md` and `.agents/` hold the rules and role definitions that AI coding agents must follow in this repository.

## Core modules

### 1. Node registry

Tracks node identity, hostname, OS and release, Red Union version, capabilities, tags, last heartbeat, resource snapshots, and lifecycle state. The Master is registered as a local hosting node without enrolling a separate Agent daemon.

### 2. Job engine

Jobs use explicit states:

```text
queued
  └── dispatched
        └── running
              ├── succeeded
              ├── failed
              ├── waiting_retry
              └── cancelled
```

Each job should include:

- UUID and idempotency key
- Target node and operation name
- Typed, validated parameters
- Requesting user or system actor
- Created, dispatched, started, and completed timestamps
- Timeout and retry policy
- Structured result or safe error information

The Master routes a local job to its local-node executor and remote jobs to the target Agent. Network loss must not cause blind retries of non-idempotent operations. Uncertain execution must be reconciled using job identity and the Agent's local journal.

### 3. Package manager

Provides a common, typed interface for installing, updating, removing, and inspecting supported software. It resolves a package definition to the appropriate OS package manager or verified external release source. It records source, version, package identity, checksum/signature verification result, job status, and outcome.

### 4. PHP manager

Manages multiple PHP versions side by side. Each version has its own binary, PHP-FPM service, configuration, and extension set. Websites can later select a PHP version and receive an isolated FPM pool. Multi-version support is part of the initial runtime MVP; multiple independent instances of the same PHP version can be considered separately if a concrete use case appears.

### 5. Web-server manager

Starts with Nginx integration. Apache support follows as a separate adapter. The manager validates generated configuration before reload and must preserve the last known-good configuration if validation fails.

### 6. Database manager

Starts with MySQL/MariaDB installation and service/database/user management. PostgreSQL is a subsequent extension. Customer database data remains on the node where the database engine is installed; it is not copied to the Master as panel metadata.

### 7. Local and remote execution

Both execution paths use the same named operation definitions:

- Master: Control Plane invokes the local-node adapter directly; no Agent daemon or loopback Agent service is installed.
- Additional VPS: Agent receives an authenticated job and invokes its local operation registry.

Privileged system changes must be constrained to allowlisted operations with validated arguments, filesystem boundaries, timeouts, and audit records.

## Software sources and package management

### External sources first

The initial Software Center uses external sources because the project and server resources are limited. Red Union will not initially host its own package mirror, binary repository, or software CDN.

Preferred source types:

1. Official Ubuntu/Debian repositories
2. Official upstream/vendor APT repositories with scoped signing keys
3. Official release pages such as GitHub/GitLab releases, when a signed or verifiable artifact is provided
4. Direct package or archive URLs when the publisher and integrity information can be verified

Examples of upstream sources to evaluate for supported operating systems:

- Ubuntu packages: https://packages.ubuntu.com/
- PHP packages and version availability: https://packages.sury.org/php/
- Nginx packages: https://nginx.org/en/linux_packages.html
- MySQL APT repository: https://dev.mysql.com/downloads/repo/apt/
- MariaDB repositories: https://mariadb.org/download/
- PostgreSQL packages: https://www.postgresql.org/download/linux/ubuntu/

These are source references, not a promise that every repository is enabled by default or compatible with every OS release. Compatibility must be checked before installation. Prefer the operating system's supported packages where they meet the requirement.

### Installer safety requirements

- Require HTTPS for remote sources.
- Verify APT repository signatures and use repository-specific keyrings with `signed-by`; do not use deprecated global trust approaches.
- Verify package signatures or published checksums where available.
- A checksum confirms artifact integrity relative to the checksum source; it does not prove the publisher is trustworthy.
- Never execute an arbitrary `curl | bash` command from the UI as root.
- Do not allow a manifest to inject unrestricted shell commands.
- Use typed installation methods and allowlisted package names, service names, paths, and actions.
- Show the source and publisher before installation; distinguish official, vendor, community, and custom sources.
- Record package name, version, source, verification details, actor, target node, and result in the audit trail.
- Apply timeouts, output limits, and concurrency limits to installation jobs.
- Support uninstall where safe; rollback is only advertised where the package and operation provide a reliable rollback path.

### Manifest concept

Software definitions are declarative. The following is an illustrative shape, not an executable installer script:

```toml
[package]
id = "php-8.3"
name = "PHP 8.3"
category = "php"
version = "8.3"

[source]
type = "apt"
repository_profile = "ubuntu-php"

[install]
packages = [
  "php8.3-cli",
  "php8.3-fpm",
  "php8.3-mysql",
  "php8.3-curl"
]

[service]
name = "php8.3-fpm"
```

The actual repository profile, package names, and supported PHP versions must be resolved against the target OS and repository metadata. A manifest is input to the trusted package manager; it is not permission to run arbitrary commands.

## Security model

Security is foundational and must be implemented alongside the first operational modules.

- Use short-lived, single-use enrollment tokens for additional Agents.
- Give each Agent a distinct identity and revocable credentials.
- Use authenticated TLS for Agent communication; define certificate identity and rotation rules.
- Sign sensitive control messages with Ed25519 and reject expired or replayed messages.
- Define canonical serialization and protocol versioning before stabilizing RUAP.
- Do not accept arbitrary shell commands from the dashboard or API.
- Use a closed registry of named operations with typed, validated parameters.
- Never construct shell commands by interpolating user-controlled strings.
- Keep the Control Plane unprivileged where possible; delegate privileged actions to a minimal restricted executor.
- Apply equivalent restricted execution to Master-local operations without installing a full Agent daemon.
- Restrict filesystem paths and validate ownership and permissions.
- Store credentials securely; keep encryption keys outside the SQLite database.
- Enforce RBAC on every Control Plane operation.
- Record actor, target node, operation, timestamp, and outcome in audit logs.
- Rate-limit authentication and enrollment endpoints.
- Test authorization boundaries, malformed messages, replay attempts, duplicate jobs, and recovery after disconnection.

A security review and threat model are required before production use. This README does not claim that the implementation has passed an independent security audit.

## Native hosting model

The initial runtime stack is installed independently on each node. The Master can host the same kinds of workloads as an Agent while also running the Control Plane.

Each website should ultimately have:

- Its own Linux system user
- Its own document root and controlled filesystem permissions
- An isolated PHP-FPM pool when using PHP
- Explicit PHP version selection
- A generated Nginx or Apache virtual host
- Configuration validation before service reload
- Independent logs and backup configuration

Database engines and their data directories remain local to the selected node. The Control Plane stores metadata and connection references, not customer database contents.

## User interface direction

The original red/black Red Union dashboard is the primary and defining visual identity. The second dashboard reference is used selectively only for the qualities the project owner liked: a flat, clean, uncluttered presentation. Do not adopt the second reference's overall visual vibe, orange accent, or unrelated product-dashboard styling.

### Visual direction: Red Union red/black, flat and clean

- The first Red Union dashboard defines the identity: red and black/charcoal palette, Red Union branding, strong sidebar, hosting-focused content, and industrial character.
- Keep the primary reference recognizable; do not redesign it into a generic project-management dashboard.
- Apply the second reference only as a cleanliness guideline: flat surfaces, uncluttered composition, clear spacing, and easy-to-scan information. Its overall vibe is not the target.
- Use flat black/charcoal, white, and neutral-gray surfaces. No concrete texture, grain, noise, photographic background, or decorative background texture.
- Preserve strong red accents and the original dashboard's visual character. Do not introduce orange as a brand accent.
- Use clear alignment, deliberate rectangular geometry, restrained borders, and separators where they improve hierarchy; avoid excessive boxes and visual clutter.
- Keep typography bold and readable, with a clear distinction between page titles, section labels, metrics, and supporting information.
- Dashboard content should retain the first reference's server overview, system monitoring, active jobs, and recent activity, presented with the cleaner flat treatment.
- Status colors remain semantic: green for healthy, amber for warning, and red for critical.
- Extend the same visual rules across Servers, PHP, Web Servers, Databases, Software Center, Websites, Jobs, and Settings.
- Responsive layouts and accessible contrast are mandatory.

### Frontend principles

- Vue components are organized by product module and shared design-system primitives.
- API contracts remain independent of Vue so the frontend can evolve without rewriting the Rust backend.
- Use static build assets in production; Nginx serves the frontend.
- Use REST APIs for ordinary operations and SSE for job progress or live status where appropriate. WebSocket is reserved for features that genuinely require bidirectional streaming.

## Development roadmap

The roadmap is intentionally incremental. The first deliverable is a minimal, usable hosting foundation—not a complete app store or a broad infrastructure suite.

### Phase 0 — Project foundation

- [ ] Create Cargo workspace and Rust toolchain configuration
- [ ] Create Vue 3 + TypeScript + Vite frontend
- [ ] Implement the original Red Union red/black design identity with flat, clean surfaces and a responsive shell
- [ ] Create Axum API skeleton and configuration handling
- [ ] Set up SQLite migrations and WAL configuration
- [ ] Add structured logging, error handling, formatting, linting, and CI checks
- [ ] Document Master-local execution and remote Agent execution boundaries

### Phase 1 — Minimal runtime and package foundation (MVP)

- [ ] Implement typed package-manager operations
- [ ] Support official OS repositories and explicitly configured external sources
- [ ] Implement repository/source compatibility checks and signature/checksum verification
- [ ] Implement PHP multi-version installation and PHP-FPM service management
- [ ] Implement PHP extension installation and per-version configuration
- [ ] Implement Nginx installation, status, configuration validation, and safe reload
- [ ] Add Apache as a separate web-server adapter
- [ ] Implement MySQL/MariaDB installation and basic service management
- [ ] Implement database and database-user operations
- [ ] Run the same operation definitions locally on Master and remotely through Agent
- [ ] Track every installation and configuration operation as an auditable job

**MVP acceptance criteria:**

- Install and inspect supported PHP versions on a supported Ubuntu node.
- Run more than one PHP-FPM version side by side without configuration collisions.
- Install and manage Nginx; validate configuration before reload.
- Install and manage MySQL or MariaDB and create/remove databases and users safely.
- Perform the same supported operations on the Master and an enrolled Agent, using local execution on Master and Agent execution remotely.
- Reject untrusted installer commands and invalid package manifests.
- Show job progress, success, failure, and useful safe error details in the Vue UI.

### Phase 2 — Website and domain management

- [ ] Website and domain inventory
- [ ] Per-site Linux user and directory provisioning
- [ ] Nginx virtual-host provisioning
- [ ] Apache virtual-host provisioning
- [ ] Assign a PHP version and isolated PHP-FPM pool per website
- [ ] Website logs and basic health checks
- [ ] SSL certificate issuance and renewal

### Phase 3 — Hosting operations

- [ ] Backup, restore, and retention policies
- [ ] File and SFTP management
- [ ] Scheduled tasks and cron management
- [ ] PostgreSQL integration
- [ ] Improved resource quotas and per-site isolation

### Phase 4 — Additional runtimes and software

- [ ] Redis and Memcached
- [ ] Node.js runtime management
- [ ] Python runtime management
- [ ] Composer and Git deployment
- [ ] Third-party software catalog and custom external manifests

### Phase 5 — Advanced infrastructure

- [ ] Advanced monitoring and alerting
- [ ] Firewall and network management
- [ ] Storage management
- [ ] Optional Docker management
- [ ] Additional Linux distribution support

## Development setup

### Prerequisites

- Rust stable toolchain and Cargo
- Node.js LTS and npm (development/build only for Vue)
- Git
- Ubuntu 22.04 LTS and Ubuntu 24.04 LTS for initial compatibility testing

SQLite is embedded; a separate PostgreSQL server is not required for the Control Plane development baseline.

### Clone the repository

```bash
git clone <YOUR_REPOSITORY_URL> red-union
cd red-union
```

### Rust checks

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

### Frontend development

```bash
cd frontend
npm install
npm run dev
```

### Frontend production build

```bash
npm run build
```

The generated static assets are served by Nginx in production. Exact service, migration, and packaging commands will be documented when the corresponding implementation is committed. The commands above describe the intended toolchain and are not proof that the project is already runnable.

## References and inspiration

These projects and resources inform product direction and engineering choices. They are references, not codebases to copy wholesale.

### Product and architecture references

1. **Josjis** — reference for compact server-management workflows and multi-server panel ideas. Red Union has its own Rust architecture, product scope, branding, and UI direction.
   - Repository: https://github.com/mroyyan/josjis
   - Dashboard screenshot: https://github.com/mroyyan/josjis/blob/main/docs/img/dashboard.png
   - Sites screenshot: https://github.com/mroyyan/josjis/blob/main/docs/img/sites.png
2. **DockPanel** — reference for multi-server hosting and infrastructure feature scope.
   - Repository: https://github.com/ovexro/dockpanel
3. **Hyperion** — reference for Rust-based control-plane/worker architecture, SQLite usage, and signed remote operations.
   - Repository: https://github.com/nechodom/hyperion
   - Detailed comparison: `docs/prd/hyperion-comparison.md`
4. **aaPanel** — reference for per-instance PHP/runtime management UX and single-node hosting feature breadth.
   - Repository: https://github.com/aaPanel/aaPanel
   - Feature comparison: `docs/prd/aapanel-comparison.md`
5. **1Panel App Store** — reference for structured application catalog metadata and versioned app definitions.
   - Repository: https://github.com/1Panel-dev/appstore
   - Comparison: `docs/prd/1panel-appstore-comparison.md`

### Rust and platform documentation

4. Rust: https://doc.rust-lang.org/book/
5. Cargo Workspaces: https://doc.rust-lang.org/book/ch14-03-cargo-workspaces.html
6. Tokio: https://tokio.rs/
7. Axum: https://docs.rs/axum/latest/axum/
8. SQLx: https://docs.rs/sqlx/latest/sqlx/
9. Serde: https://serde.rs/
10. SQLite: https://www.sqlite.org/docs.html
11. systemd: https://systemd.io/
12. Let's Encrypt: https://letsencrypt.org/docs/

### Frontend documentation

13. Vue: https://vuejs.org/guide/
14. TypeScript: https://www.typescriptlang.org/docs/
15. Vite: https://vite.dev/guide/
16. Vue Router: https://router.vuejs.org/
17. Pinia: https://pinia.vuejs.org/
18. Lucide: https://lucide.dev/

### Design references

The two dashboard images supplied during the project discussion guide the Red Union interface, but they do not have equal influence:

- **Primary reference:** the original red/black Red Union dashboard. It defines the product identity, red accent, dark sidebar, industrial character, and hosting-oriented dashboard content. This remains the design to recognize as Red Union.
- **Secondary reference:** used selectively for its flat, clean, uncluttered presentation and clarity. Do not copy its overall vibe, orange palette, or project-management dashboard styling.

The intended result is the original Red Union red/black design made cleaner and flatter: no concrete texture, grain, noise, or decorative photographic backgrounds. It must not become a generic dashboard or a copy of the second reference.

## License

License: **TBD**.

Choose and add a license before publishing or accepting external contributions. Review the licenses of all dependencies and any assets used by the project.
