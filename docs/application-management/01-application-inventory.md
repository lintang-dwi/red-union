# 01 — Corrected Application & Infrastructure Inventory

## 1. Applications (`manifests/`)

| Application | Category | Installation | Service control | Version management | Configuration | Logs | Optimization | Health check | Alarm | Watchdog | Frontend | Backend | Master | Worker |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **Nginx** (`nginx`) | webserver | Supported | Supported (`webserver.manage_service`) | Missing | Partial (`webserver.test_config`, read-only `/config`) | Partial (read-only `/logs`) | Missing | Partial (`systemctl show`) | Missing | Missing | Partial | Partial | Supported | Supported |
| **Apache** (`apache2`) | webserver | Supported | Supported (`webserver.manage_service`) | Missing | Partial (`webserver.test_config`, read-only `/config`) | Partial (read-only `/logs`) | Missing | Partial (`systemctl show`) | Missing | Missing | Partial | Partial | Supported | Supported |
| **PHP 8.2 / 8.3** | php | Supported | Supported (`php.manage_service`) | Partial (multi-version install & per-site selection; no global CLI switch) | Supported (`php.update_config`, `php.install_extension`) | Partial (`php.read_logs` + `/logs`) | Partial (FPM `pm.*` via `php.update_config`) | Partial (`systemctl show`) | Missing | Missing | Supported (`PhpManageModal`) | Partial | Supported | Supported |
| **MySQL / MariaDB** | database | Supported | Supported (`database.manage_service`) | Missing | Partial (read-only `/config`) | Partial (read-only `/logs`) | Missing | Partial (`systemctl show`) | Missing | Missing | Partial | Partial | Supported | Supported |
| **PostgreSQL** (`postgresql`) | database | Supported (`package.install`) | Missing | Missing | Partial (read-only `/config`) | Missing | Missing | Partial (`systemctl show`) | Missing | Missing | Partial | Missing | Partial | Partial |
| **Redis** (`redis-server`) | cache | Supported (`package.install`) | Missing | Missing | Partial (read-only `/config`) | Partial (read-only `/logs`) | Missing | Partial (`systemctl show`) | Missing | Missing | Partial | Missing | Partial | Partial |
| **Memcached** (`memcached`) | cache | Supported (`package.install`) | Missing | Missing | Partial (read-only `/config`) | Missing | Missing | Partial (`systemctl show`) | Missing | Missing | Partial | Missing | Partial | Partial |
| **Node.js LTS** (`nodejs-lts`) | runtime | Supported (`package.install`) | Unsupported (CLI runtime) | Missing | Unsupported | Unsupported | Unsupported | Missing (binary check only) | Unsupported | Unsupported | Partial | Partial | Supported | Supported |
| **Python 3** (`python3`) | runtime | Supported (`package.install`) | Unsupported (CLI runtime) | Missing | Unsupported | Unsupported | Unsupported | Missing (binary check only) | Unsupported | Unsupported | Partial | Partial | Supported | Supported |

## 2. Discovered Infrastructure Modules (`operation-registry` & `api/`)

| Component | Classification | Backend Operations | API & Frontend |
|---|---|---|---|
| **SSL / Let's Encrypt** | Infrastructure module | `website.issue_ssl`, `website.renew_ssl` | `websites.rs`, `WebsitesView.vue` |
| **Backup** | Infrastructure module | `backup.create`, `backup.restore`, `backup.offsite_sync` | `jobs.rs`, `WebsitesView.vue` |
| **Cron** | Infrastructure module | `cron.upsert`, `cron.remove` | `jobs.rs` |
| **DNS** | Infrastructure module | `dns.rs` | `frontend/src/modules/dns/` |
| **Firewall (UFW)** | Infrastructure module | `firewall.allow_port`, `firewall.deny_port` | `MonitoringView.vue` |
| **SFTP** | Infrastructure module | `sftp.configure_user` | `jobs.rs` |
| **Storage & Docker** | Infrastructure module | `storage.inspect`, `docker.status` | `MonitoringView.vue` |
| **phpMyAdmin** | Web application | **Missing** (not in `manifests/` or `operation-registry`) | Missing |
| **Pure-FTPd** | System service | **Missing** (not in `manifests/` or `operation-registry`) | Missing |
