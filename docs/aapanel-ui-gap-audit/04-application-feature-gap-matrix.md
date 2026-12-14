# 04 — Application Feature Gap Matrix

Legend: FULL / PARTIAL / MISSING / NOT_APPLICABLE / UNVERIFIED. aaPanel column = defined in `soft.js` `get_config_menu` (plugin internals UNVERIFIED). Red Union column = traced to source (docs 03, 05). Nothing was run on a live VPS, so no row is "verified live".

## 4.1 Navigation & information architecture
| Item | aaPanel | Red Union | Gap |
|---|---|---|---|
| Central App Store → Settings dialog flow | FULL (`soft.html`, `set_soft_config`) | PARTIAL (Manage button → `ServiceManageModal`/`PhpManageModal`) | modal only; no app detail route |
| Sidebar for core modules | FULL (19 entries) | PARTIAL (10 entries) | PHP/Web Servers pages routed but not in sidebar; no Files, Cron, Backup, Security/Firewall, Logs, Terminal pages |
| Pin app to home | FULL (`add_index`) | MISSING | low priority |

## 4.2 Application management UX
| App | Feature | aaPanel | Red Union | Gap |
|---|---|---|---|---|
| Nginx | Overview/status | FULL | PARTIAL | real `systemctl show` but Master-local, no auth |
| Nginx | Service control | FULL | PARTIAL | job via `webserver.manage_service`; not live-tested |
| Nginx | Start on boot | FULL | PARTIAL | `ServiceAction::Enable/Disable` exists; UI displays state from local systemctl |
| Nginx | Version switching | FULL (`change_version`) | MISSING | `version_switch:false` |
| Nginx | Optimization | FULL (`nginx_set`) | PARTIAL | form present, Apply doesn't persist (UI only) |
| Nginx | Config editor | FULL | PARTIAL | `GET/PUT /applications/{id}/config` atomic + validate + rollback; unauthenticated, bypasses job/audit |
| Nginx | Error/Access log | FULL | PARTIAL | `tail`/journalctl; no log format management |
| Nginx | Load status | FULL (`nginx_status`) | MISSING | no stub_status collector |
| Apache | same set + `apache_status` | FULL | PARTIAL/MISSING as Nginx | same gaps |
| PHP | Service, extensions, config, logs | FULL | PARTIAL | `php.manage_service`, `php.install_extension`, `php.update_config`, `php.read_logs` registered |
| PHP | Upload/timeout shortcut tabs, config-file editor, FPM profile, load status, slow log, phpinfo | FULL | MISSING | no ops/endpoints |
| PHP | Disabled functions, optimization, session | FULL | UNVERIFIED | UI tabs exist; save wiring not traced to a registered operation |
| MySQL/MariaDB | Service/boot | FULL | PARTIAL | `database.manage_service` |
| MySQL | Port/data path/SSL/slow log/status | FULL | MISSING | none registered |
| PostgreSQL | any management | UNVERIFIED (not in repo) | MISSING | manifest only (`manifests/databases/postgresql.toml`); capability flags only |
| Redis | Service control | UNVERIFIED (plugin) | MISSING | UI error "not yet registered" |
| Redis | Persistence (RDB/AOF) | UNVERIFIED | MISSING | UI `<select>` without backend |
| Memcached | Status/settings | FULL (`memcached_status/_set`) | MISSING | manifest + flags only |
| phpMyAdmin | PHP version/safety | FULL | MISSING | no manifest |
| Pure-FTPd / FTP | FTP page, logs | FULL (`ftp.html`, `pureftpd_log`) | MISSING | only `sftp.configure_user` op |
| Node.js / Python | project managers | FULL (`mod/project/nodejs`, `python`) | MISSING | manifests only; runtimes should not get service controls |
| Docker | full page | FULL | PARTIAL | `docker.status` only |

## 4.3 Installation
| Item | aaPanel | Red Union | Gap |
|---|---|---|---|
| Catalog + categories + search | FULL | PARTIAL | table of manifests; no search/category tabs/cards |
| Dependency display & mutex | FULL (`get_dep_list`, `check_mutex`) | PARTIAL | manifest `dependencies` field exists; not rendered |
| Version selection | FULL | MISSING | one version per manifest id |
| Install progress/log | FULL | PARTIAL | job state via SSE; no streamed install log |
| Uninstall confirm | FULL | PARTIAL | `package.remove` exists; confirm UX unverified |
| Update | FULL (`get_plugin_upgrades`) | MISSING | |
| Installed detection | FULL | PARTIAL | `/software/installed` = Master `dpkg-query` + job history, not per node |

## 4.4 Monitoring & logs
| Item | aaPanel | Red Union | Gap |
|---|---|---|---|
| Server metrics | FULL (`/control`) | PARTIAL | `crates/monitoring` snapshots; unauthenticated GET |
| Per-app load/connections | FULL | MISSING | |
| Alarm / Watchdog | UNVERIFIED (no source) | MISSING | `alarm`/`watchdog` appear **only** as `true` flags in `capabilities_for`; zero implementation |

## 4.5 Security & authorization
| Item | Red Union | Gap |
|---|---|---|
| `/applications/*` (8 routes) | `AuthUser` count in `applications.rs` = **0** | all endpoints, incl. `PUT config`, are unauthenticated |
| `/software/installed`, `/monitoring`, `/nodes` GET | no `AuthUser` | information disclosure |
| Mutations via `/applications/*` | no audit event, no RBAC, no job | violates TypedOperation/Job/Audit invariants |

## 4.6 Multi-server
| Item | Red Union | Gap |
|---|---|---|
| Node-aware app status/config/logs | none of the `/applications/*` handlers take `node_id` | Worker nodes never queried; UI shows Master data for any selected node |
| Service control routing | `fleet.dispatchJob({node_id})` → Master-local or Agent | correct for nginx/apache/mysql/mariadb |
