---
trigger: always_on
description: Core architectural invariants, topology, and repository structure rules for Red Union.
---

# Core Architecture Rules — Red Union

These rules are non-negotiable architectural invariants derived from the Red Union specification.

## 1. Topology & Node Roles

1. **Master is also a hosting node**: The Master VPS runs the Rust Control Plane and can host customer websites, PHP-FPM, web servers, databases, and SSL certificates.
2. **No separate Agent daemon on Master**: Never install, configure, or run `apps/agent` or a loopback Agent service on the Master. Master-local hosting operations must go through `apps/control-plane`'s `local_node` adapter and the restricted local executor.
3. **Agent autonomy**: Additional VPSs run `apps/agent` and their own native hosting stack. Existing websites, web servers, PHP-FPM pools, and databases on an Agent must continue operating if the Master or network connection is unavailable.
4. **No central runtime dependency**: End-user website traffic must never proxy through or depend on the Control Plane. Each node serves its own sites and databases locally.
5. **Native Linux services first**: Manage native Ubuntu (22.04 LTS / 24.04 LTS) services via `systemd`. Do not require Docker for core hosting, and do not bundle or mirror PHP, Nginx, or database binaries inside Red Union.

## 2. Lightweight Monolith & Persistence

1. **Control Plane modular monolith**: Keep HTTP API handling and job dispatching inside `apps/control-plane`. Do not split into microservices or add message brokers (RabbitMQ, Kafka, Redis) without a demonstrated, measured workload requirement.
2. **SQLite for panel metadata**: Use SQLite in **WAL mode** with an explicit `busy_timeout` for Control Plane metadata (`migrations/sqlite/`). Keep write transactions short and aggregate monitoring snapshots rather than high-frequency raw writes.
3. **No PostgreSQL/Redis on Master in MVP**: Do not introduce PostgreSQL or Redis into the Control Plane stack in MVP.
4. **Customer databases stay local**: Customer MySQL/MariaDB (and later PostgreSQL) data lives on the target hosting node. The Control Plane stores only metadata and connection references.
5. **Agent local journal**: `apps/agent` maintains a small local SQLite job journal for crash recovery and idempotency.

## 3. Repository & Module Discipline

1. **Shared domain logic in `crates/`**: Place reusable domain types, protocol schemas, operation definitions, and system adapters in `crates/`. Never duplicate operation logic between Master-local execution (`apps/control-plane/src/local_node`) and remote execution (`apps/agent`).
2. **Pre-scaffolded repository layout**: The full target directory tree from `README.md` is pre-created with `.gitkeep` placeholders. Only register crates and apps in `Cargo.toml` workspace `members` as their milestone is actively implemented, and do not add dead stub business logic for future phases.
3. **Declarative manifests only**: `manifests/` holds declarative TOML package/runtime definitions consumed by `crates/package-manager`. Manifests must never contain executable shell scripts.
4. **Static frontend**: `frontend/` compiles to static assets served by Nginx in production. Never require a Node.js runtime server in production.

## 4. Job Engine & Reconciliation

1. **Explicit state machine**: Jobs must follow `queued -> dispatched -> running -> (succeeded | failed | waiting_retry | cancelled)`.
2. **Idempotency & recovery**: Every job carries a UUID, an idempotency key, target node, typed operation name, validated parameters, actor, timestamps, timeout, and retry policy.
3. **No blind retries**: Network disconnects must never blindly re-execute non-idempotent operations. Reconcile uncertain state using job identity and the Agent's local journal.
