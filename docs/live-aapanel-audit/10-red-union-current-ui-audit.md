# 10 — Red Union Current UI Audit

- **Frontend**: `frontend/src/modules/software-center/{SoftwareCenterView,ServiceManageModal,PhpManageModal}.vue`, `modules/php/PhpRuntimesView.vue`, `modules/websites/WebsitesView.vue`, `modules/databases/DatabasesView.vue`, `modules/dns/DnsView.vue`, `modules/servers/{ServersView,NodeCapabilitiesPanel}.vue`.
- **Gaps**:
  - `apps/control-plane/src/api/applications.rs` has 0 `AuthUser` checks and no `node_id` parameter (Master-local only).
  - `ServiceManageModal.vue` Nginx/Redis Optimization Apply and Redis Persistence `<select>` do not persist changes to backend.
  - Several views (`DashboardView`, `MonitoringView`, `SoftwareCenterView`, `ServiceManageModal`, `PhpRuntimesView`, `WebsitesView`, `SetupWizardView`) still have raw `fetch()` calls outside `controlPlaneApi`.
