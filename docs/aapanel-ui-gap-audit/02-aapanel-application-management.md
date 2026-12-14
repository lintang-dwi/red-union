# 02 — aaPanel Application Management Workflows

All entries cite `BTPanel/static/js/soft.js` unless noted. Plugin-side backends are absent from the repo (see doc 01).

## Entry point & flow
1. `/soft` page (`templates/default/soft.html`) → `soft.get_list` renders catalog table with Status (running/stopped), "Display in homepage", Location, and a **Settings** button.
2. **Settings** → `soft.set_soft_config(name)` (line 1124) opens a layered dialog: left menu from `get_config_menu(name)`, right pane from `get_tab_contents(key)`.
3. Service control (start/stop/restart/reload) is the first tab for Nginx/Apache/PHP/MySQL (`panelPlugin.py: check_status, getPluginStatus, setPluginStatus`).
4. Install: `install_plugin` → async task (`install_async`, `BTTask`) with progress in the message box; dependency prompt via `get_dep_list`; mutual-exclusion checks via `check_mutex` (e.g. Nginx vs Apache).
5. Version switch: `change_version` tab → install a different version (with compile-args for source builds via `get_make_args`).

## Per-application behaviour
**Nginx/Apache** — tabs: Service, Config file editor, Version, Optimization (`nginx_set`/`apache_set`: worker/connection/timeout/gzip/upload-size style fields), Load status (`nginx_status`/`apache_status`, i.e. stub_status/server-status), Log format, Error log. Failure behaviour: server-side validation message returned to a toast; config edits are validated (`web_conf` module).

**PHP** — 14 tabs (service, extensions install/uninstall, configuration form, upload limit, timeout limit, config file, FPM profile, disabled functions, optimization (concurrency plan, pm mode, max_children…), load status, session config (files/redis/memcache), logs, slow log, phpinfo). Backends: `get_php_status`, `get_php_session`, `get_fpm_logs`, `get_slow_logs`, `get_phpinfo`, `set_php_config`, `set_fpm_config`, `set_dis_fun`.

**MySQL** — data directory change, port, SSL, runtime status, performance status, error log, slow log; plus Optimization & Config via public tabs.

**Redis / Memcached** — Redis exposes only a status tab in this file; Memcached has status + settings. Redis config/persistence in aaPanel: UNVERIFIED (plugin not in repo).

**phpMyAdmin** — selects PHP version, access safety (port/auth); **Pure-FTPd** — log management (+ FTP page `/ftp`, `ftp.html`, with user/quota management).

**Node.js / Python** — project-style managers in `mod/project/nodejs` and `mod/project/python` (create project, run via supervisor/pm2-like process, bind domain); **not** App Store service tabs.

## UX patterns worth reproducing (concept only)
Single modal with a left tab rail; status pill + inline Start/Stop/Restart/Reload; "Refresh" on every data tab; form fields with inline hint text; destructive confirmation dialogs; install dialog shows dependency list and mutual-exclusion warnings; post-install the row switches Install → Settings.

## Licensing note
`license.txt` is the "AAPANEL Open Source License Agreement" (custom, not OSI). Use as UX/workflow reference only; no code, strings, icons or assets are copied.
