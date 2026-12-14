# 06 — Software Center Gap Analysis

## aaPanel (`soft.js`, `panelPlugin.py`)
Catalog by category with search and pagination (`get_list`, `get_soft_list`, `get_types`); installed vs. available distinguished by status columns and an Install → Settings button swap; dependency and conflict prompts (`get_dep_list`, `check_mutex`, `check_dependent`); resource pre-checks (cpu/mem/os limit); async install with task progress (`install_async`, `check_setup_task`); version info and upgrades (`get_version_info`, `get_plugin_upgrades`); offline package import/export; uninstall (`uninstall_plugin`); pin to home.

## Red Union (`SoftwareCenterView.vue`, `crates/package-manager`)
Present: manifest table (id, version, category, publisher/trust); Install/Remove buttons dispatching `package.install|remove`; "Host Installed" badge (host `dpkg-query` outside Red Union); Manage button opening `PhpManageModal` (php category) or `ServiceManageModal` (all others); job state polling for the active install; manifests list supports `dependencies` and `health_check` (added in aaPanel adoption phase).

## Gaps
| Need | Status | Evidence |
|---|---|---|
| Category tabs + search | MISSING | single table, no filter state |
| Application cards/detail page | MISSING | modal only |
| Version selection | MISSING | manifests `php-8.2.toml`, `php-8.3.toml` are separate ids; no per-app version list; PHP 8.1/8.4 absent from manifests |
| Dependency display/conflict check | PARTIAL | schema yes, UI/enforcement no |
| Installation log streaming | MISSING | job summary only |
| Update controls | MISSING | |
| Uninstall confirmation | UNVERIFIED | |
| Installed detection per node | PARTIAL (wrong scope) | Master `dpkg-query` for all nodes |
| Manage entry for apps without backend | PARTIAL | modal opens for redis/memcached/postgresql but most actions unavailable; the UI should hide unsupported tabs from capability data |
| Manifest coverage | PARTIAL | present: nginx, apache2, mariadb, mysql, postgresql, redis, memcached, php-8.2/8.3, nodejs, python; absent: phpmyadmin, pure-ftpd, php 8.1/8.4 |

## Direction (own architecture)
Keep TOML manifests + trusted external APT sources (no binary mirror). Add manifest fields for `versions[]`, `conflicts[]`, `service.unit`, `capabilities[]`, and a node-scoped inventory table filled by an `package.inspect` job per node.
