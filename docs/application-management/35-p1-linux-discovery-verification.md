# 35 — P1 Linux Discovery Verification

- **Status**: **NOT VERIFIED** (no Ubuntu 22.04/24.04 Linux host available in this Windows environment).
- **Code Verified**: `apps/control-plane/src/api/applications.rs` (`get_status`, `nginx -v` stderr parsing, `systemctl show`, `config_available`, `error_log_available`, `access_log_available`, `discovered_at`, `data_source`).
