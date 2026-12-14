# 32 — Nginx Reference Adapter

- **Overview**: `version`, `state`, `health`, `startup_enabled`, `config_available`, `error_log_available`, `access_log_available`, `discovered_at`.
- **Service**: `start`, `stop`, `restart`, `reload`, `enable`, `disable` via `webserver.manage_service`.
- **Config & Logs**: Atomic config write + `nginx -t` validation + backup/restore + error/access/service logs.
