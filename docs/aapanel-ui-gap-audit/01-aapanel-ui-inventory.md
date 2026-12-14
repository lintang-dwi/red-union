# 01 — aaPanel UI Inventory (read-only)

Source: `D:\Project Production\rustpanel\aapanel\aaPanel` (not modified). Audit method: file listing + targeted greps; no code executed.

## Important limitation
The repository has **no `plugin/` directory** (`Test-Path aaPanel\plugin` = False). The per-application management UIs for Redis, Nginx tuning, Apache tuning, MySQL, phpMyAdmin, Pure-FTPd etc. are rendered by `soft.js` from plugin metadata, but the plugin backends (`*_main.py`) are downloaded at runtime and are **not inspectable here**. Statements about those internals are marked UNVERIFIED.

## Top-level navigation (`config/menu.json`, 19 entries)
Home `/`, Website `/site`, WP Toolkit `/wp/toolkit`, FTP `/ftp`, Databases `/database`, Docker `/docker`, Monitor `/control`, Security `/firewall`, WAF `/waf`, Mail Server `/mail`, Files `/files`, Node `/node`, Logs `/logs`, AI `/ai`, Domains `/ssl_domain`, Terminal `/xterm`, Account `/whm`, Cron `/crontab`, App Store `/soft`, Settings `/config`.

Templates: `BTPanel/templates/default/{soft,software,site,database,ftp,firewall,firewall_new,files,crontab,control,docker,logs,xterm,config}.html`. Front-end logic: `BTPanel/static/js/{soft,site,database,files,crontab,firewall,control,docker,logs,config,term}.js` (jQuery, string-built HTML).

## App Store (`/soft`) implementation
- `soft.js:get_list(page,type,search)` renders the catalog; category via `type` filter (`panelPlugin.py:get_types`, `get_soft_list`).
- `soft.js:get_config_menu(name)` (line 998) builds the per-application management sidebar from a static map; `get_tab_contents(key)` (line 1261) renders each tab.
- Install/uninstall: `panelPlugin.py:install_plugin`, `install_async`, `uninstall_plugin`, with pre-checks `check_deps`, `check_mutex`, `check_dependent`, `check_cpu_limit`, `check_mem_limit`, `check_os_limit`, `check_install_limit`, `check_setup_task`.
- Versions: `get_version_info`, `tips_version`, `get_plugin_upgrades`; dependency UI `soft.js:get_dep_list`; offline package `input_zip`/`export_zip`/`update_zip`.
- Cache/other: `flush_cache`, `set_coexist`, `get_index_list` (pin to home), `get_usually_plugin`, `get_make_args` (compile args).

## Backend modules observed
`class/` (v1) and `class_v2/` (v2): `databaseModel`, `filesModel`, `firewallModel`, `logsModel`, `monitorModel`, `projectModel`, `safeModel`, `sslModel`, `crontabModelV2`, `btdockerModelV2`, `overviewV2`, `wp_toolkit`, `power_mta`. `mod/project/`: agent, backup_restore, cloud_storage, docker, java, mail, migrate, node, nodejs, php, project_import, proxy, push, python, ssh. `mod/base/`: backup_tool, database_tool, git_tool, process, web_conf, ssh_executor.

## Application management tab sets found in `soft.js` (`get_config_menu`, line 998–1122)
| Application | Tabs defined in repo |
|---|---|
| All (public) | `config` (Config edit), `change_version` |
| Nginx | `nginx_set` (Optimization), `nginx_status` (Load status), `nginx_format_log`, `log` (error log) |
| Apache | `apache_set`, `apache_status`, `apache_format_log`, `log` |
| OpenLiteSpeed | `openliMa_set` |
| MySQL (`mysqld`) | `change_data_path`, `change_mysql_port`, `change_mysql_ssl`, `get_mysql_run_status`, `get_mysql_status`, `mysql_log`, `mysql_slow_log` |
| phpMyAdmin | `phpmyadmin_php`, `phpmyadmin_safe` (public menu emptied) |
| Memcached | `memcached_status`, `memcached_set` |
| Redis | `get_redis_status` (only one tab defined in this file) |
| Tomcat | `log` |
| Pure-FTPd | `pureftpd_log` (+ public tabs) |
| PHP | `fpm_config`, `set_fpm_config`, `set_php_config`, `set_upload_limit`, `set_timeout_limit`, `set_dis_fun`, `get_php_status`, `get_php_session`, `get_fpm_logs`, `get_slow_logs`, `get_phpinfo`, `change_version` |

Not found in `soft.js` tab map: PostgreSQL, Node.js, Python as App Store service tabs (Node/Python are managed as *projects* under `mod/project/nodejs`, `mod/project/python`). PostgreSQL management: UNVERIFIED (not in repo).
