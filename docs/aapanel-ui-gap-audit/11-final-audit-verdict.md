# 11 — Final Audit Verdict

Scope: read-only. No source in either repository was modified; only files under `docs/aapanel-ui-gap-audit/` were created. Nothing was executed on a live VPS; no tests were re-run in this audit.

## Counts
- aaPanel: 19 top-level modules (`config/menu.json`); 10 application management tab sets in `soft.js` (nginx, apache, openlitespeed, mysqld, phpmyadmin, memcached, redis, tomcat, pureftpd, php); 15 `mod/project` subsystems. Plugin backends absent from repo.
- Red Union inspected: 25 frontend files, 12 API handler files, 16 crates, 11 manifests, 39 registered TypedOperations (names listed in doc 05).

## Status summary (application-management scope, ~30 rows in doc 04)
- FULL equivalents: none verified end-to-end (no live testing; also every FULL-looking path has a gap below).
- PARTIAL: service control (nginx/apache/mysql/mariadb), start-on-boot, config edit/validate/restore, logs, PHP service/extensions/config/logs, installed detection, Software Center listing, monitoring.
- MISSING: version switching, Nginx/Apache load status, Redis/Memcached/PostgreSQL operations, Redis persistence, alarms, watchdog, phpMyAdmin, FTP, PHP slow log/phpinfo/FPM profile, Docker beyond `status`, Node/Python projects.
- UNVERIFIED: PHP disabled-functions/optimization/session save wiring; uninstall confirmation; offline-node behaviour; aaPanel Redis/PostgreSQL internals (plugin code not in repo).

## Most significant findings
1. **Security (critical)**: all 8 `/applications/*` routes — including `PUT …/config` that overwrites `/etc/nginx/nginx.conf` etc. — have no authentication, RBAC, job, or audit; `/software/installed`, `/monitoring`, and node listing are also unauthenticated.
2. **Correctness (critical)**: application status/config/logs/installed-state are Master-local but presented for whichever node is selected.
3. **Simulated UI**: Nginx/Redis "Optimization → Apply" and Redis "Persistence" do not persist anything; `capabilities_for` advertises alarm/watchdog/port_management that do not exist.
4. **Earlier verdict withdrawn**: reports claiming API-centralization PASS and no residue were based on a non-recursive glob; 13 raw `fetch` sites exist in 7 views.
5. Architectural gaps: no per-node software inventory; no generic service operation; job results carried in `summary`.

## Needs new architecture
Per-node application inventory + app-operation family + capability descriptors (docs 09/10). Everything else extends existing crates.

## Recommended sequence
P0.1 → P0.4 → P0.2/0.3 → P1.1–1.3 → P1.4/1.5 → P1.6 → P2 per app → P3.

## First feature to implement
**P0.1 + P0.4 together**: add `AuthUser`/RBAC (and tests) to `/applications/*`, `/software/installed`, `/monitoring`, `GET /nodes`, and route the 13 raw `fetch` calls through `controlPlaneApi` with the Bearer token. Small, removes the critical exposure, and unblocks node-scoping.

## Top five UX improvements for aaPanel-level completeness
1. Node-scoped application page with Master/Worker badge and real per-node installed state.
2. Real Optimization forms (Nginx/Apache/PHP-FPM/Redis) that load current values and apply through validate → atomic write → reload → rollback.
3. Service tab for every managed app (Redis, Memcached, PostgreSQL, PHP-FPM) with start-on-boot toggle and live status.
4. Logs + load status (error/access/slow, stub_status/INFO/stats) with filter and refresh.
5. Software Center v2: categories, search, dependency/conflict display, version selection, streamed install progress, uninstall confirmation.

## Test-evidence separation
Unit/integration (Rust mocks): exist for registry, job routing, provisioning, DNS provider. Frontend Vitest: 6 tests, API client only. Browser runtime: not run. Live Ubuntu VPS: not run. No tests cover `applications.rs`.
