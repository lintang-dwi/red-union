# 17 — Frontend API Client Consolidation

## Summary
All 13 remaining raw `fetch(` call sites across 7 Vue views and `fleet.ts` were migrated into `controlPlaneApi` in `frontend/src/services/apiClient.ts` with typed DTOs in `frontend/src/types/api.ts`.

## Migrated Call Sites
- `frontend/src/modules/dashboard/DashboardView.vue`: `/monitoring` → `controlPlaneApi.getMonitoring(token, signal)` with `AbortController` cleanup.
- `frontend/src/modules/monitoring/MonitoringView.vue`: `/monitoring` → `controlPlaneApi.getMonitoring(token, signal)` with error surfacing & `AbortController`.
- `frontend/src/modules/php/PhpRuntimesView.vue`: `/software/installed` → `controlPlaneApi.getInstalledSoftware(token, nodeId)`.
- `frontend/src/modules/software-center/SoftwareCenterView.vue`: `/software/installed` → `controlPlaneApi.getInstalledSoftware(token, nodeId, signal)` with node-change watcher & `AbortController`.
- `frontend/src/modules/websites/WebsitesView.vue`: `/software/installed` → `controlPlaneApi.getInstalledSoftware(token, nodeId)`.
- `frontend/src/modules/software-center/ServiceManageModal.vue`: all 7 `/applications/{id}/*` calls migrated to `controlPlaneApi.{getApplicationStatus,getApplicationConfig,getApplicationLogs,listApplicationConfigHistory,saveApplicationConfig,validateApplicationConfig,restoreApplicationConfig}` passing `fleet.targetNodeForAction?.id` and `AbortSignal`.
- `frontend/src/modules/settings/SetupWizardView.vue` & `frontend/src/stores/fleet.ts`: migrated `/setup/initialize` and `/setup/status` to `controlPlaneApi`.
- `frontend/src/modules/servers/NodeCapabilitiesPanel.vue` & `frontend/src/modules/dns/DnsView.vue`: now pass `fleet.authToken` for GET calls.

## Hardening in `frontend/src/services/apiClient.ts`
- `encodeURIComponent()` on all path parameters (`nodeId`, `websiteId`, `zoneId`, `recordId`, `appId`).
- `URLSearchParams` helper (`buildQuery`) for query parameters (`limit`, `node_id`, `type`, `q`).
- Content-type-aware JSON/non-JSON error parsing into `ApiClientError(message, status, code)` (`isUnauthorized`, `isForbidden`, `isUnavailable`).
- `204 No Content` and empty response handling without JSON parse errors.
- Global `setUnauthorizedHandler` wired in `fleet.ts` to clear stale sessions and disconnect SSE on `401`.
- Recursive scan across `frontend/src` (excluding `apiClient.test.ts`): **0 remaining raw `fetch(` calls outside `apiClient.ts`**.
