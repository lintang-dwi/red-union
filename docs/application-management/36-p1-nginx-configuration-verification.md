# 36 — P1 Nginx Configuration Verification

- **Status**: **NOT VERIFIED** on live Linux (`nginx -t`); **PASS** in unit/mock tests (`validates_application_config_operations_and_rejects_traversal`, `failed_nginx_config_test_preserves_last_known_good_config`).
- **Code Verified**: `ManagedAppId::Nginx` (`/etc/nginx/nginx.conf`), `write_with_backup` + `restore_backup`, separate `save_config` vs `webserver.manage_service` reload.
