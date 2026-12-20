# Execution Boundaries: Master-Local vs. Remote Agent

This document defines the Phase 0 architectural boundary between Master-local hosting execution and remote Agent execution in **Red Union**.

## 1. Core Rule

- **Master VPS** runs `apps/control-plane` and hosts workloads directly via `apps/control-plane/src/local_node/`.
- **Master NEVER runs `apps/agent`** or a loopback Agent service.
- **Additional VPSs** run `apps/agent` and connect outbound to the Master over authenticated HTTPS/TLS using **RUAP (Red Union Agent Protocol)**.

## 2. Shared Operation Symmetry

Both execution paths must invoke the **exact same** typed operation definitions and restricted execution rules:

| Layer | Master-Local Path | Remote Agent Path |
|---|---|---|
| Job Scheduling & Audit | `apps/control-plane` (`jobs` + `database` + `audit`) | `apps/control-plane` (`jobs` + `database` + `audit`) |
| Transport | In-process handoff to `local_node` | Outbound TLS + Ed25519-signed RUAP messages |
| Local Recovery Journal | Control Plane SQLite WAL | Agent local SQLite job journal |
| Operation Validation | `crates/operation-registry` | `crates/operation-registry` |
| Privileged Execution | `crates/operation-executor` (restricted) | `crates/operation-executor` (restricted) |
| Runtime Adapters | `crates/{package,php,webserver,database}-manager` | `crates/{package,php,webserver,database}-manager` |

## 3. Non-Negotiable Safety Boundaries

1. **Zero arbitrary shell**: Neither `local_node` nor `apps/agent` may execute `sh -c "..."` or interpolate user input into commands.
2. **Closed registry**: Only named, typed operations registered in `crates/operation-registry` may execute.
3. **Filesystem safety & OS guardrails**: Paths are canonicalized with `..`/NUL rejection, checked against configured roots (defaulting to full Ubuntu `/` access on Master and Agent), guarded against virtual kernel mounts (`/proc`, `/sys`, `/dev`, `/run`), and protected from destructive mutations on critical OS root directories.
4. **Availability isolation**: Agent nodes keep serving local websites and databases even if the Control Plane or network is unreachable.
