# 03 — Red Union UI Inventory (verified against source)

Frontend: `frontend/src` — 25 `.vue`/`.ts` files (list gathered with recursive `Get-ChildItem`).

## Navigation
`components/layout/AppShell.vue` sidebar entries (10): Dashboard `/`, Servers, Monitoring, Software Center, Databases, Websites, DNS, Hosting Ops, Jobs, Settings.
`router/index.ts` additionally routes `/php` (`PhpRuntimesView.vue`) and `/webservers` (`WebServersView.vue`) which have **no sidebar entry**.

## Views / components
| File | Role | Data source (verified) |
|---|---|---|
| `modules/software-center/SoftwareCenterView.vue` | Manifest table; Install/Remove; Manage button | `controlPlaneApi.listManifests`, raw `fetch("/api/v1/software/installed")` (line 16), `fleet.dispatchJob(package.install\|remove)` |
| `modules/software-center/ServiceManageModal.vue` | Generic app modal: Overview, Service, Optimization, Config File, Logs, Monitoring, Persistence (conditional) | raw `fetch` to `/applications/{id}/{status,config,logs,config/history,config/validate,config/restore}` (lines 68–135); `fleet.dispatchJob` for `webserver.manage_service` / `database.manage_service` only |
| `modules/software-center/PhpManageModal.vue` | PHP tabs: service, extensions, configuration, disabled functions, optimization, session, logs | `fleet.dispatchJob` (`php.manage_service`, `php.update_config` at lines 146/154) |
| `modules/php/PhpRuntimesView.vue` | Standalone PHP page (older), 7 tabs | raw `fetch` `/software/installed` (line 24), `fleet.dispatchJob` |
| `modules/webservers/WebServersView.vue` | Web server ops | `fleet.dispatchJob` |
| `modules/websites/WebsitesView.vue` | Provision, SSL, git deploy, suspend/unsuspend, alias add/remove | `controlPlaneApi`, raw `fetch` `/software/installed` (line 29), `fleet.dispatchJob` |
| `modules/databases/DatabasesView.vue` | DB lifecycle | `fleet.dispatchJob` |
| `modules/dns/DnsView.vue` | Zones/records | `controlPlaneApi` (centralised) |
| `modules/servers/{ServersView,NodeCapabilitiesPanel}.vue` | Nodes, enrollment, capabilities | `controlPlaneApi` |
| `modules/dashboard/DashboardView.vue`, `modules/monitoring/MonitoringView.vue` | Metrics | raw `fetch("/api/v1/monitoring")` (lines 35 / 28) |
| `modules/jobs/{JobsView,HostingOpsView}.vue` | Jobs/ops | `fleet` store + SSE |
| `modules/settings/{SettingsView,SetupWizardView}.vue` | Auth/setup | `controlPlaneApi`, raw `fetch("/api/v1/setup/initialize")` |

## Correction of earlier claims
Earlier reports (`docs/api-client-hardening/07`, `docs/frontend-runtime-verification/05`) stated *API centralization: PASS* and *no direct fetch in production views*. That scan used `Select-String -Path "frontend\src\**\*.vue"`, which in PowerShell does **not** recurse, so `modules/*/*.vue` were never scanned. A recursive scan finds **13 raw `fetch(` call sites in 7 view files** (table above) outside `apiClient.ts`. Those PASS verdicts are withdrawn; see doc 11.

## Application-management features present in the UI (evidence-based)
- Overview (status/health/PID) — reads `/applications/{id}/status` (real `systemctl show`, **Master-local only**).
- Service buttons Start/Stop/Restart/Reload/Enable/Disable — wired only for nginx/apache2/mysql-server/mariadb-server; other apps show the error *"not yet registered in operation-registry"* (line 201).
- Optimization tab — Nginx form uses hard-coded local defaults (`nginxOpt`, lines ~37–48) not loaded from the server; **Apply** calls `validateConfig()` only (never writes). Redis/Memcached form (`bindHost`, `servicePort`, `maxMemory`) is local state; **Apply** calls `dispatchService('restart')` (restart, not apply settings).
- Persistence tab — a local `<select>` bound to `persistenceMode`; no save handler, no backend.
- Config editor + validate + history/restore — real backend routes (doc 05) but unauthenticated and Master-local.
- Logs — real: `tail` of allowlisted files / `journalctl -u`.
- Monitoring tab — shows the same live status block (no load/metrics series).
- Not present in UI at all: Version switching, Alarm, Watchdog, Load status (stub_status), Slow logs, phpinfo, FPM pool profile editor, upload/timeout shortcut tabs.
