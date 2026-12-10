# 04 — Application-Specific Management

- **Nginx (`nginx`)**: `webserver.manage_service` (`start`, `stop`, `restart`, `reload`, `status`), `webserver.test_config` (`nginx -t`), config `/etc/nginx/nginx.conf`, logs `/var/log/nginx/error.log` & `access.log`.
- **Apache (`apache2`)**: `webserver.manage_service`, `webserver.test_config` (`apache2ctl configtest`), config `/etc/apache2/apache2.conf`, logs `/var/log/apache2/error.log` & `access.log`.
- **PHP (`php-8.2`, `php-8.3`)**: `php.manage_service`, `php.install_extension`, `php.update_config` (with `php-fpm -t` validation), FPM pool optimization (`pm.*`), session handler (`files`/`redis`/`memcached`), logs `/var/log/php<ver>-fpm.log`.
- **MySQL / MariaDB (`mysql-server`, `mariadb-server`)**: `database.manage_service`, `database.create`, `database.drop`, `database.user_create`, `database.user_drop`, config `/etc/mysql/...`, logs `/var/log/mysql/error.log`.
- **PostgreSQL (`postgresql`)**: `systemd` service status/control, config `/etc/postgresql/16/main/postgresql.conf`, port `5432`.
- **Redis (`redis-server`)**: `systemd` service status/control, config `/etc/redis/redis.conf`, persistence (`RDB`/`AOF`), bind `127.0.0.1` by default, port `6379`, log `/var/log/redis/redis-server.log`.
- **Memcached (`memcached`)**: `systemd` service status/control, config `/etc/memcached.conf`, port `11211`.
- **Node.js / Python (`nodejs-lts`, `python3`)**: CLI runtime health check (binary version).
