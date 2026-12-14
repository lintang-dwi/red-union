# 11 — Live UI Feature Gap Matrix

| Application / Area | Feature | Live aaPanel 8.0.8 | Red Union | Gap |
|---|---|---|---|---|
| **Nginx** | Service + Reload | FULL | PARTIAL | `webserver.manage_service` exists; not live-verified |
| **Nginx** | Optimization (`worker_processes`, `gzip`, buffers) | FULL | PARTIAL | Form exists; Apply only runs `validateConfig()` |
| **Nginx** | Load status (`stub_status`) | FULL | MISSING | No `stub_status` collector |
| **Nginx** | Switch version | FULL | MISSING | No multi-version manifest |
| **MySQL** | Storage path, Port, Current status, Optimization, Slow/Binary log, Memory protection | FULL | MISSING | Only `database.manage_service` & DB/user CRUD |
| **Redis** | Service, Optimization, Current status (`INFO`), Set Persistence (RDB/AOF), Logs | FULL | MISSING | UI `<select>` only; no `TypedOperation` |
| **PHP** | Service, Extensions, Config, Logs | FULL | PARTIAL | `php.manage_service`, `php.install_extension`, `php.update_config`, `php.read_logs` |
| **PHP** | FPM profile, Slow log, Load average, phpinfo | FULL | MISSING | No backend ops |
| **Software Center** | Categories, Search, Pagination, Install Modal | FULL | PARTIAL | Flat manifest table; no search/categories/version selector |
