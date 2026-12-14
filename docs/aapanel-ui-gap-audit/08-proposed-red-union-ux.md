# 08 — Proposed Red Union Application-Management UX

Principles: capability-driven (tabs appear only when the backend operation exists), node-scoped, job-backed, flat red/black styling already in `design-system/`.

## Layout
`Software Center` → application card (status pill, node, version, Manage) → **Application page** `/software/:nodeId/:appId` (route instead of modal) with header: name · version · node (Master local | Worker) · status · actions.

## Capability-to-tab mapping (source of truth: backend `GET /nodes/{id}/applications/{app}/capabilities`, derived from registered operations — not from hard-coded booleans)
| App | Tabs |
|---|---|
| Nginx | Service (start/stop/restart/reload) · Start on Boot · Overview/Info · Version · Optimization · Config file · Logs (error/access) · Load status |
| Apache | same as Nginx (MPM/ports in Optimization) |
| PHP (per version) | Service · Extensions · Configuration · Upload/Timeout (presets of Configuration) · FPM pool · Disabled functions · Session · Logs · Slow log · Load · phpinfo (read-only) |
| MySQL/MariaDB | Service · Start on Boot · Databases (link) · Configuration · Optimization · Logs (error/slow) · Monitoring · Durability (`innodb_flush_log_at_trx_commit`, binlog) |
| PostgreSQL | Service · Boot · Configuration · Logs · Monitoring · Durability (`fsync`, WAL) |
| Redis | Service · Boot · Configuration · Optimization (`maxmemory`, policy) · **Persistence (RDB/AOF)** · Logs · Monitoring (`INFO`) |
| Memcached | Service · Boot · Configuration (memory, port, bind) · Logs · Monitoring (stats) |
| phpMyAdmin | PHP version · Access safety (when a manifest exists) |
| Pure-FTPd | Service · Boot · Users (`/ftp`) · Logs |
| Node.js / Python | **No service tabs** — runtime/version only; process management belongs to a separate "Projects" feature if added |

## Terminology
- *Service Startup* = systemd enable/disable (`ServiceAction::Enable/Disable`).
- *Data Persistence* = only Redis (RDB/AOF) and database durability. Nginx/Apache never show it.

## States
Every tab: loading skeleton, empty, error (safe backend message), job-in-progress banner with link to `/jobs`, and "node offline" read-only mode. Destructive actions (stop, uninstall, restore) use a confirm dialog. No success toast until the job reaches `succeeded`.

## Reuse
Keep `ServiceManageModal` styling tokens; replace the hard-coded `if (id === …)` blocks with a small descriptor registry (`appDescriptors.ts`) mapping app → tabs → operations, validated against backend capabilities.
