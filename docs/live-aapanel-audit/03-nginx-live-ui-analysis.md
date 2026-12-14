# 03 — Nginx Live UI Analysis (`1.30.6`)

Screenshots: `screenshots/03-nginx-webserver.png`, `screenshots/04-nginx-optimization.png`.

- **Tabs**: `Service` | `Web server` (default) | `Config file` | `Switch version` | `Load status` | `Optimization` | `Error log`.
- **Service**: `Current state：Start`, `Stop` / `Restart` / `Reload`, `Alert me when status stops` switch + `Alarm Setting`, `Daemon` switch (`Default check every 1 minute, can be changed in Cron`).
- **Web server**: `Multi-WebServer Hosting` switch, port warning, table (`Nginx`, `Openlitespeed`, `Apache` with `Restart`/`Repair`), `Set website default service` (`PHP Project`, `WP Toolkit`).
- **Config file**: `nginx.conf` multiline editor (`Ctrl+F`, `Ctrl+S`, `Ctrl+H`), `Save` button.
- **Switch version**: Version dropdown (`nginx 1.30.8`), `Switch` button.
- **Load status**: `Total accepts`, `Total handled`, `Total requests`, `Reading`, `Writing`, `Waiting`, `Active connections`, `Worker process`, `Nginx CPU usage`, `Nginx memory usage`.
- **Optimization**: `worker_processes` (`auto`), `worker_connections` (`51200`), `keepalive_timeout` (`60`), `gzip` (`Open`), `gzip_min_length` (`1` KB), `gzip_comp_level` (`5`), `client_max_body_size` (`50` MB), `server_names_hash_bucket_size` (`512`), `client_header_buffer_size` (`32` KB), `client_body_buffer_size` (`512` KB), `Save` button.
- **Error log**: `/www/wwwlogs/nginx_error.log`, line radios (`50`, `100`, `500`, `All`).
