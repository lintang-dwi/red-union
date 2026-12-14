# 09 — Prioritized Implementation Roadmap (proposal only — nothing implemented)

Complexity: S/M/L. Every item must use TypedOperation + Job Engine + audit; none may add shell strings.

## P0 — Correctness & security (blockers for any further UI work)
| # | Item | aaPanel ref | Current RU | Needed | Cx |
|---|---|---|---|---|---|
| 0.1 | Authenticate + authorize `/applications/*`, `/software/installed`, `/monitoring`, `GET /nodes` | n/a | 0 `AuthUser` in `applications.rs` | add `AuthUser`, new `Permission::ReadApplications` / `ManageApplicationConfig`; tests for 401/403 | S |
| 0.2 | Move application status/config/log/validate into TypedOperations (`app.status`, `app.read_config`, `app.write_config`, `app.read_logs`, `app.validate_config`, `app.config_history`, `app.restore_config`) executed via `operation-executor` with path allowlist (`crates/security` containment) and audit | `get_tab_contents` / `web_conf` | inline `tokio::process` in handler | new operations, executor impls, job-result retrieval, audit | M–L |
| 0.3 | Node-scope everything (`node_id` param, Agent execution) and per-node installed inventory (`package.inspect` jobs → table `node_software`) | — | Master-only | migration + API + UI node header | M |
| 0.4 | Route every UI request through `controlPlaneApi` (13 raw `fetch` sites) + typed responses + auth header | — | 7 views | refactor + Vitest | S |

## P1 — Core management
| # | Item | Needs | Cx |
|---|---|---|---|
| 1.1 | Capability descriptor from registered ops (replace `capabilities_for` booleans); hide unsupported tabs | backend capability endpoint, `appDescriptors.ts` | S |
| 1.2 | Service control for redis-server, memcached, postgresql, php-fpm (all via generic `service.manage` op with unit allowlist) | new op + `AllowedBinary::Systemctl` reuse | S–M |
| 1.3 | Start-on-boot status/toggle surfaced consistently | `systemctl is-enabled` in `app.status` | S |
| 1.4 | Nginx/Apache optimization that actually writes (templated include file, validate, atomic, reload, rollback) | `webserver-manager` template, op `webserver.apply_tuning` | M |
| 1.5 | Logs viewer (error/access/service) via ops with size/line limits, filtering | `app.read_logs` | S |
| 1.6 | Software Center v2: categories, search, dependency/conflict display, install log, uninstall confirm | manifest `conflicts`, UI | M |

## P2 — Application-specific
| Item | Cx |
|---|---|
| Redis: config + persistence (RDB/AOF) write via `redis.apply_config` with `CONFIG REWRITE`-free file edit + validation | M |
| MariaDB/MySQL: config/optimization/slow-log tabs; port change; durability presets | M–L |
| PostgreSQL management (`postgresql.conf`, `pg_hba` read-only first) | M |
| Memcached config + stats | S |
| PHP: FPM pool profile, upload/timeout presets, slow log, load status, phpinfo (read-only), disabled functions/session persistence verification | M |
| phpMyAdmin manifest + safe exposure; Pure-FTPd manifest + FTP users | M–L |

## P3 — Advanced
Version switching (multi-version manifests, side-by-side where supported); alarm rules (extend `crates/monitoring::evaluate_alerts` with per-app rules + notification); watchdog (systemd `Restart=` drop-in managed by op, **not** a custom daemon); app updates; per-app metrics (stub_status, redis INFO, mysql status). Cx: M–L each.

## Testing for each item
Unit tests on operation validation, integration tests with `MockRunner` (pattern in `tests/integration/*.rs`), Vitest for descriptors/API client, and an Ubuntu 24.04 live checklist — **none of the above has live-VPS verification yet**.
