---
description: Master agent handbook and multi-agent operating guide for the Red Union repository.
---

# Red Union — Agent Handbook (`AGENTS.md`)

Welcome to **Red Union**, a self-hosted, Rust-based multi-server hosting and infrastructure control panel for Linux VPS fleets (initial target: ~10 Ubuntu 22.04/24.04 LTS nodes).

## 1. Authoritative Documents

Before making architectural, security, product, or UI decisions, consult:

- **Rules**: `.agents/rules/00-core-architecture.md`, `.agents/rules/01-security-and-execution.md`, `.agents/rules/02-rust-backend.md`, `.agents/rules/03-frontend-and-ui.md`
- **Project Context**: `docs/context/project-context.md`
- **UI/UX Design System**: `docs/ui/design-system.md`
- **Product Requirements (PRD)**: `docs/prd/PRD.md`
- **Specification Source**: `README.md` (canonical product vision & roadmap)

## 2. Non-Negotiable Invariants (Quick Reference)

1. **Master is also a hosting node**, and **never runs a separate Agent daemon**. Master-local operations use `apps/control-plane/src/local_node` + the shared restricted executor.
2. **Agent autonomy**: Websites and databases on Agent VPSs must keep serving traffic if the Master or network is unreachable.
3. **Zero arbitrary shell**: All system actions go through `crates/operation-registry` (typed, allowlisted) and `crates/operation-executor` (restricted). Never interpolate user input into shell commands and never run `curl | bash`.
4. **Lightweight stack**: Rust (`tokio`, `axum`, `sqlx`), SQLite (WAL mode) on Master for panel metadata, small SQLite local journal on Agent, Vue 3 + TypeScript + Vite static frontend served by Nginx. No PostgreSQL/Redis/Docker required in MVP.
5. **Visual identity**: Flat, clean **Red Union red/black/charcoal/white/neutral** design. **Never** use orange accents, concrete/grain textures, or generic pastel SaaS styling.
6. **Incremental implementation**: The target directory tree from `README.md` is pre-scaffolded with `.gitkeep` files, but only implement and wire crates/modules that belong to the active roadmap phase (start with Phase 0 -> Phase 1 MVP).

## 3. Specialized Agent Roster

Delegate domain-specific work to the corresponding agent role defined in `.agents/agents/`:

| Role | Spec File | Primary Ownership |
|---|---|---|
| **Rust Control Plane Architect** | `.agents/agents/rust-architect.md` | Cargo workspace, `apps/control-plane`, `crates/core`, `database`, `auth`, `job-engine`, `audit`, SQLite migrations, REST/SSE APIs |
| **Agent & Runtime Engineer** | `.agents/agents/agent-runtime-engineer.md` | `apps/agent`, `crates/protocol` (RUAP), `operation-registry`, `operation-executor`, `package-manager`, `php-manager`, `webserver-manager`, `database-manager`, `system-adapter`, `manifests/` |
| **Security Auditor** | `.agents/agents/security-auditor.md` | `crates/security` (Ed25519, mTLS, enrollment), RBAC enforcement, path/argument sanitization, manifest safety, threat modeling |
| **Frontend & UI Engineer** | `.agents/agents/frontend-ui-engineer.md` | `frontend/` (Vue 3 + TS + Vite), `design-system/`, flat red/black UI components, module views, SSE live job streaming, WCAG AA accessibility |
| **QA & Reliability Engineer** | `.agents/agents/qa-reliability-engineer.md` | `tests/{integration,protocol,recovery}/`, job idempotency, replay rejection, disconnect reconciliation, Ubuntu 22.04/24.04 verification |

## 4. Standard Workflow for Any Change

1. **Check phase & scope**: Confirm the task aligns with `docs/prd/PRD.md` and does not violate `.agents/rules/`.
2. **Design before coding**: For cross-crate or protocol changes, verify types in `crates/core` and `crates/protocol` first so Master-local and remote Agent paths stay 100% aligned.
3. **Implement cleanly**: Avoid `.unwrap()` in production Rust, enforce RBAC + audit logging on all mutating endpoints, and use CSS tokens in Vue.
4. **Verify**:
   - Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`
   - Frontend: `npm run build` (and typecheck/lint once configured)
5. **Update docs**: Keep `docs/context/project-context.md` and relevant `docs/` specs accurate when contracts or architecture evolve.
