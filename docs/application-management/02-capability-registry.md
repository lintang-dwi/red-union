# 02 — Corrected Capability Registry & Evidence Matrix

## 1. Explicit Capability State Model

Capabilities must use explicit states rather than optimistic booleans:
- `Supported` — Full backend `TypedOperation`, RBAC, Job Engine, execution, tests, and frontend integration exist.
- `Unsupported` — Not applicable to the application (e.g. `service_control` for CLI runtimes `nodejs-lts`, `python3`).
- `Planned` — Intended by architecture/roadmap, but backend handler/tests do not yet exist.
- `Unavailable` — Temporarily unavailable (e.g. Worker node offline or package not installed).

## 2. Capability Evidence Matrix

| Application | Capability | Operation | Backend Handler | API | Tests | Frontend | Verified Status |
|---|---|---|---|---|---|---|---|
| `nginx` / `apache2` | Service control & reload | `webserver.manage_service` | `webserver-manager` | `/api/v1/jobs` | Yes | `ServiceManageModal` | **Supported** |
| `nginx` / `apache2` | Config validation | `webserver.test_config` | `webserver-manager` | `/api/v1/jobs` | Yes | `ServiceManageModal` | **Supported** |
| `nginx` / `apache2` | Config edit & rollback | Missing | Missing | Read-only `/config` | No | Missing | **Planned** |
| `nginx` / `apache2` | Alarm & Watchdog | Missing | Missing | Missing | No | Missing | **Planned** |
| `php-8.2` / `php-8.3` | FPM service control | `php.manage_service` | `php-manager` | `/api/v1/jobs` | Yes | `PhpManageModal` | **Supported** |
| `php-8.2` / `php-8.3` | Extensions & `php.ini` | `php.install_extension`, `php.update_config` | `php-manager` | `/api/v1/jobs` | Yes | `PhpManageModal` | **Supported** |
| `php-8.2` / `php-8.3` | Global CLI version switch | Missing (only per-site FPM) | Missing | Missing | No | Missing | **Planned** |
| `mysql-server` / `mariadb-server` | Service control | `database.manage_service` | `database-manager` | `/api/v1/jobs` | Yes | `ServiceManageModal` | **Supported** |
| `mysql-server` / `mariadb-server` | DB & user CRUD | `database.create/drop`, `database.user_create/drop` | `database-manager` | `/api/v1/jobs` | Yes | `DatabasesView` | **Supported** |
| `mysql-server` / `mariadb-server` | Config edit, optimization, alarm | Missing | Missing | Read-only `/config` | No | Missing | **Planned** |
| `postgresql` | Service control | Missing | Missing | `/status` only | No | `ServiceManageModal` | **Planned** |
| `redis-server` | Service control & persistence | Missing | Missing | `/status`, `/config`, `/logs` | No | `ServiceManageModal` | **Planned** |
| `memcached` | Service control | Missing | Missing | `/status`, `/config` | No | `ServiceManageModal` | **Planned** |
| `nodejs-lts` / `python3` | Service control | N/A | N/A | N/A | N/A | Hidden | **Unsupported** |

## 3. Recommended Implementation Sequence

1. **Nginx / Apache**: Atomic config edit + `nginx -t` / `apache2ctl configtest` validation + rollback + bounded access/error log viewer.
2. **PHP**: Config rollback, slow log viewer, and explicit distinction between multi-version install, per-site PHP selection, and active CLI `update-alternatives`.
3. **MySQL / MariaDB**: Config edit/validation, connection/memory optimization, and log viewer.
4. **PostgreSQL**: Add `postgresql` to `database-manager` / `operation-registry` after verifying Ubuntu 22.04/24.04 unit & config paths.
5. **Redis / Memcached**: Add `cache.manage_service` & `redis.update_config` (`127.0.0.1` bind protection + persistence) to `operation-registry`.
6. **Health Checks, Alarms & Watchdog**: SQLite tables (`application_alarms`, `application_watchdogs`), opt-in scheduler, and alert history.
7. **Remaining Apps**: `phpMyAdmin` (panel-proxied, public access disabled by default) and `Pure-FTPd` if added to `manifests/`.
