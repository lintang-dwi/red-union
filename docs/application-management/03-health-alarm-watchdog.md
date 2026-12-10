# 03 — Health Check, Alarm & Watchdog

## 1. Health Checks (`D1`)

Health checks distinguish four states: `healthy`, `degraded`, `unhealthy`, `unknown`.
- **Service-backed apps** (`nginx`, `apache2`, `php8.2-fpm`, `php8.3-fpm`, `mysql`, `mariadb`, `postgresql`, `redis-server`, `memcached`): checked via `systemctl is-active <unit>` + `systemctl show <unit> --property=MainPID,SubState,ActiveEnterTimestamp`.
- **CLI runtimes** (`nodejs-lts`, `python3`): checked via binary presence (`node --version`, `python3 --version`).
- Offline Worker nodes report `unknown` rather than stale cached values.

## 2. Alarm Settings (`D2`)

Stored in SQLite (`application_alarms` table) per `(node_id, app_id)`:
- `alert_on_stop`: bool
- `alert_on_health_fail`: bool
- `alert_on_restart_loop`: bool
- `alert_on_recovery_fail`: bool
- `cooldown_seconds`: integer (default `300`)
- Alert history recorded in `application_alert_events` (audit-logged). External notification channels (email/webhook) are marked unavailable until configured.

## 3. Watchdog / Automatic Recovery (`D3`)

Stored in SQLite (`application_watchdogs` table) per `(node_id, app_id)`:
- **Opt-in by default** (`enabled = false`).
- `interval_seconds` (default `60`), `failure_threshold` (default `3`), `max_restarts` (default `3`), `cooldown_seconds` (default `300`).
- **Safety**: Never restarts services during manual shutdown/maintenance, enforces `max_restarts` to prevent restart loops, and records every recovery attempt in `audit_events`.
