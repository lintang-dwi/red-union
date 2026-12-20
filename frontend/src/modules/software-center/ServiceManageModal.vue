<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type {
  ApplicationCapabilities,
  ApplicationStatusResponse,
  PackageManifest,
  RedisInfoResponse,
} from "@/types/api";

const props = defineProps<{ manifest: PackageManifest }>();
const emit = defineEmits<{ close: []; action: [operation: "package.install" | "package.remove"] }>();

type ServiceTab =
  | "overview"
  | "service"
  | "optimization"
  | "config"
  | "logs"
  | "monitoring"
  | "persistence";

const fleet = useFleetStore();
const activeTab = ref<ServiceTab>("overview");
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

const isNginx = computed(() => props.manifest.package.id === "nginx");

const nginxOpt = ref({
  worker_processes: "auto",
  worker_connections: 1024,
  keepalive_timeout: 65,
  gzip: "on",
  gzip_min_length: "1k",
  gzip_comp_level: 5,
  client_max_body_size: "50m",
  server_names_hash_bucket_size: 128,
  client_header_buffer_size: "32k",
  client_body_buffer_size: "128k",
});

const bindHost = ref("127.0.0.1");
const servicePort = ref(props.manifest.package.id === "redis-server" ? 6379 : 11211);
const maxMemory = ref("256mb");
const persistenceMode = ref<"rdb" | "aof" | "none">("rdb");

const liveStatus = ref<ApplicationStatusResponse | null>(null);
const appCapabilities = ref<ApplicationCapabilities | null>(null);
const redisInfo = ref<RedisInfoResponse | null>(null);
const liveConfig = ref<string>("");
const liveLogs = ref<string[]>([]);
const logType = ref<"error" | "access" | "service">("error");
const logSearch = ref("");
const configBackups = ref<string[]>([]);
let detailsAbort: AbortController | null = null;

async function loadAppDetails(): Promise<void> {
  const token = fleet.authToken;
  if (!token) {
    errorMsg.value = "Sign in as Operator or Admin to inspect application state.";
    return;
  }
  const id = props.manifest.package.id;
  const nodeId = fleet.targetNodeForAction?.id;
  detailsAbort?.abort();
  detailsAbort = new AbortController();
  const signal = detailsAbort.signal;

  errorMsg.value = null;
  const [capsRes, statusRes, configRes, logsRes, histRes] = await Promise.allSettled([
    controlPlaneApi.getApplicationCapabilities(token, id, signal),
    controlPlaneApi.getApplicationStatus(token, id, nodeId, signal),
    controlPlaneApi.getApplicationConfig(token, id, nodeId, signal),
    controlPlaneApi.getApplicationLogs(
      token,
      id,
      { node_id: nodeId, type: logType.value, q: logSearch.value },
      signal,
    ),
    controlPlaneApi.listApplicationConfigHistory(token, id, nodeId, signal),
  ]);

  if (capsRes.status === "fulfilled") appCapabilities.value = capsRes.value;
  if (statusRes.status === "fulfilled") liveStatus.value = statusRes.value;
  if (id === "redis-server") {
    controlPlaneApi
      .getRedisInfo(token, nodeId, signal)
      .then((info) => {
        redisInfo.value = info;
      })
      .catch(() => {
        redisInfo.value = null;
      });
  }
  if (configRes.status === "fulfilled") liveConfig.value = configRes.value.content;
  if (logsRes.status === "fulfilled") liveLogs.value = logsRes.value.lines;
  if (histRes.status === "fulfilled") configBackups.value = histRes.value.backups;

  if (statusRes.status === "rejected" && !(statusRes.reason instanceof DOMException)) {
    errorMsg.value =
      statusRes.reason instanceof Error
        ? statusRes.reason.message
        : "Failed to load application status.";
  } else if (configRes.status === "rejected" && !(configRes.reason instanceof DOMException)) {
    errorMsg.value =
      configRes.reason instanceof Error
        ? configRes.reason.message
        : "Unable to read configuration on this node.";
  }
}

async function saveConfig(): Promise<void> {
  if (!fleet.authToken) {
    errorMsg.value = "Sign in as Operator or Admin before saving configuration.";
    return;
  }
  const id = props.manifest.package.id;
  const nodeId = fleet.targetNodeForAction?.id;
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await controlPlaneApi.saveApplicationConfig(
      fleet.authToken,
      id,
      liveConfig.value,
      nodeId,
    );
    feedback.value = res.output || "Configuration validated and applied.";
    void loadAppDetails();
  } catch (err) {
    errorMsg.value =
      err instanceof Error ? err.message : "Configuration validation failed (rolled back).";
  }
}

async function validateConfig(): Promise<void> {
  if (!fleet.authToken) {
    errorMsg.value = "Sign in as Operator or Admin before validating configuration.";
    return;
  }
  const id = props.manifest.package.id;
  const nodeId = fleet.targetNodeForAction?.id;
  feedback.value = null;
  errorMsg.value = null;
  try {
    const data = await controlPlaneApi.validateApplicationConfig(fleet.authToken, id, nodeId);
    if (data.valid) {
      feedback.value = `Validation passed: ${data.output || "OK"}`;
    } else {
      errorMsg.value = `Validation failed: ${data.output}`;
    }
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Validation request failed.";
  }
}

async function restoreBackup(backupName: string): Promise<void> {
  if (!fleet.authToken) {
    errorMsg.value = "Sign in as Operator or Admin before restoring backups.";
    return;
  }
  const id = props.manifest.package.id;
  const nodeId = fleet.targetNodeForAction?.id;
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await controlPlaneApi.restoreApplicationConfig(
      fleet.authToken,
      id,
      backupName,
      nodeId,
    );
    feedback.value = res.output || `Restored ${backupName}.`;
    void loadAppDetails();
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Restore failed.";
  }
}

const tabs = computed(() => {
  const caps = appCapabilities.value;
  const list: Array<{ id: ServiceTab; label: string }> = [
    { id: "overview", label: "Overview" },
  ];
  if (!caps || caps.service_control) {
    list.push({ id: "service", label: "Service" });
  }
  if (!caps || caps.configuration) {
    list.push({ id: "config", label: "Config File" });
  }
  if (!caps || caps.error_logs || caps.access_logs) {
    list.push({ id: "logs", label: "Logs" });
  }
  if (props.manifest.package.id === "redis-server") {
    list.push({ id: "monitoring", label: "Monitoring" });
  }
  if (caps?.persistence) {
    list.push({ id: "persistence", label: "Persistence" });
  }
  return list;
});

function handleKeydown(ev: KeyboardEvent): void {
  if (ev.key === "Escape") emit("close");
}

function configPathFor(id: string): string {
  if (id === "redis-server") return "/etc/redis/redis.conf";
  if (id === "nginx") return "/etc/nginx/nginx.conf";
  if (id === "apache2") return "/etc/apache2/apache2.conf";
  if (id === "mysql-server") return "/etc/mysql/mysql.conf.d/mysqld.cnf";
  if (id === "mariadb-server") return "/etc/mysql/mariadb.conf.d/50-server.cnf";
  if (id === "postgresql") return "/etc/postgresql/16/main/postgresql.conf";
  if (id === "memcached") return "/etc/memcached.conf";
  return `/etc/${id}/`;
}

async function dispatchService(action: string): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    errorMsg.value = "No target node selected.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;

  const id = props.manifest.package.id;
  let operation = "";
  let parameters: Record<string, unknown> = {};

  if (id === "nginx" || id === "apache2") {
    operation = "webserver.manage_service";
    parameters = { engine: id === "apache2" ? "apache" : "nginx", action };
  } else if (id === "mysql-server" || id === "mariadb-server") {
    operation = "database.manage_service";
    parameters = { engine: id === "mariadb-server" ? "mariadb" : "mysql", action };
  } else if (id === "redis-server") {
    operation = "redis.manage_service";
    parameters = { action };
  } else {
    errorMsg.value = `Service control (${action}) for ${id} is not yet registered in operation-registry.`;
    return;
  }

  try {
    const res = await fleet.dispatchJob({
      node_id: target.id,
      operation,
      parameters,
    });
    feedback.value = `Queued ${action} for ${id} (job ${res.job.id}).`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch service action.";
  }
}

onMounted(() => {
  window.addEventListener("keydown", handleKeydown);
  void loadAppDetails();
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeydown);
  detailsAbort?.abort();
});
</script>

<template>
  <div
    class="ru-modal-backdrop"
    role="dialog"
    aria-modal="true"
    :aria-label="`Manage ${manifest.package.name}`"
    @click.self="emit('close')"
  >
    <div class="ru-surface ru-modal">
      <header class="ru-modal__header">
        <div>
          <strong>{{ manifest.package.name }} ({{ manifest.package.version }})</strong>
          <span v-if="fleet.targetNodeForAction" class="ru-mono" style="margin-left: 10px; font-size: 12px;">
            Node: {{ fleet.targetNodeForAction.hostname }} ({{ fleet.targetNodeForAction.role }})
          </span>
        </div>
        <button type="button" class="ru-btn ru-btn--secondary" @click="emit('close')">
          Close
        </button>
      </header>

      <div v-if="feedback" class="ru-feedback-bar" role="status">{{ feedback }}</div>
      <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

      <div class="ru-modal__body">
        <nav class="ru-modal__tabs" aria-label="Service sections">
          <button
            v-for="tab in tabs"
            :key="tab.id"
            type="button"
            class="ru-modal__tab"
            :class="{ 'ru-modal__tab--active': activeTab === tab.id }"
            @click="activeTab = tab.id"
          >
            {{ tab.label }}
          </button>
        </nav>

        <div class="ru-modal__content">
          <div v-if="activeTab === 'overview'" class="ru-tab-pane">
            <div class="ru-cli-box">
              <div class="ru-eyebrow">Application Overview</div>
              <div class="ru-mono">Name: {{ manifest.package.name }} ({{ manifest.package.version }})</div>
              <div class="ru-mono">Status: {{ liveStatus?.state ?? "Unknown" }} | Health: {{ liveStatus?.health ?? "Unknown" }}</div>
              <div class="ru-mono">Start on Boot: {{ liveStatus?.startup_enabled === null || liveStatus?.startup_enabled === undefined ? "Unknown" : liveStatus.startup_enabled ? "Enabled" : "Disabled" }}</div>
              <div class="ru-mono">PID: {{ liveStatus?.pid ?? "Unavailable" }}</div>
              <div class="ru-mono">Config Path: {{ configPathFor(manifest.package.id) }}</div>
            </div>
          </div>

          <div v-else-if="activeTab === 'service'" class="ru-tab-pane">
            <div class="ru-row-actions">
              <button type="button" class="ru-btn ru-btn--primary" @click="dispatchService('start')">Start</button>
              <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchService('stop')">Stop</button>
              <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchService('restart')">Restart</button>
              <button type="button" class="ru-btn ru-btn--dark" @click="dispatchService('reload')">Reload</button>
            </div>
            <div class="ru-cli-box">
              <div class="ru-eyebrow">Start on Boot: {{ liveStatus?.startup_enabled === null || liveStatus?.startup_enabled === undefined ? "Unknown" : liveStatus.startup_enabled ? "Enabled" : "Disabled" }}</div>
              <div class="ru-row-actions">
                <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchService('enable')">Enable Start on Boot</button>
                <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchService('disable')">Disable Start on Boot</button>
              </div>
            </div>
            <div class="ru-cli-box">
              <div class="ru-eyebrow">Installed Packages</div>
              <code class="ru-mono">{{ manifest.install.packages.join(", ") }}</code>
            </div>
            <div class="ru-row-actions">
              <button type="button" class="ru-btn ru-btn--secondary" @click="emit('action', 'package.install')">
                Reinstall / Verify
              </button>
              <button type="button" class="ru-btn ru-btn--secondary" @click="emit('action', 'package.remove')">
                Uninstall
              </button>
            </div>
          </div>

          <div v-else-if="activeTab === 'optimization'" class="ru-tab-pane">
            <div v-if="isNginx" class="ru-kv-grid">
              <label class="ru-kv-label">Worker processes</label>
              <input v-model="nginxOpt.worker_processes" type="text" class="ru-input ru-mono" />
              <label class="ru-kv-label">Worker connections</label>
              <input v-model.number="nginxOpt.worker_connections" type="number" class="ru-input ru-mono" />
              <label class="ru-kv-label">Connection timeout (s)</label>
              <input v-model.number="nginxOpt.keepalive_timeout" type="number" class="ru-input ru-mono" />
              <label class="ru-kv-label">Gzip compression</label>
              <select v-model="nginxOpt.gzip" class="ru-select">
                <option value="on">Enabled</option>
                <option value="off">Disabled</option>
              </select>
              <label class="ru-kv-label">Min file size (KB)</label>
              <input v-model="nginxOpt.gzip_min_length" type="text" class="ru-input ru-mono" />
              <label class="ru-kv-label">Compression level (1-9)</label>
              <input v-model.number="nginxOpt.gzip_comp_level" type="number" min="1" max="9" class="ru-input ru-mono" />
              <label class="ru-kv-label">Max upload size</label>
              <input v-model="nginxOpt.client_max_body_size" type="text" class="ru-input ru-mono" />
              <label class="ru-kv-label">Server name hash size</label>
              <input v-model.number="nginxOpt.server_names_hash_bucket_size" type="number" class="ru-input ru-mono" />
              <label class="ru-kv-label">Header buffer size</label>
              <input v-model="nginxOpt.client_header_buffer_size" type="text" class="ru-input ru-mono" />
              <label class="ru-kv-label">Body buffer size</label>
              <input v-model="nginxOpt.client_body_buffer_size" type="text" class="ru-input ru-mono" />
            </div>
            <div v-else class="ru-kv-grid">
              <label class="ru-kv-label">Bind Address</label>
              <input v-model="bindHost" type="text" class="ru-input ru-mono" />
              <label class="ru-kv-label">Port</label>
              <input v-model.number="servicePort" type="number" class="ru-input ru-mono" />
              <label class="ru-kv-label">Max Memory</label>
              <input v-model="maxMemory" type="text" class="ru-input ru-mono" />
            </div>
            <div>
              <button type="button" class="ru-btn ru-btn--primary" @click="isNginx ? validateConfig() : dispatchService('restart')">
                Apply Changes
              </button>
            </div>
          </div>

          <div v-else-if="activeTab === 'config'" class="ru-tab-pane">
            <div class="ru-cli-box">
              <div class="ru-eyebrow">Configuration File: {{ configPathFor(manifest.package.id) }}</div>
            </div>
            <textarea v-model="liveConfig" rows="10" class="ru-input ru-mono" />
            <div class="ru-row-actions">
              <button type="button" class="ru-btn ru-btn--secondary" @click="validateConfig">Validate</button>
              <button type="button" class="ru-btn ru-btn--primary" @click="saveConfig">Save & Apply</button>
            </div>
            <div v-if="configBackups.length > 0" class="ru-cli-box">
              <div class="ru-eyebrow">Configuration History</div>
              <div v-for="b in configBackups.slice(0, 5)" :key="b" class="ru-row-actions">
                <span class="ru-mono">{{ b }}</span>
                <button type="button" class="ru-btn ru-btn--secondary" @click="restoreBackup(b)">Restore</button>
              </div>
            </div>
          </div>

          <div v-else-if="activeTab === 'monitoring'" class="ru-tab-pane">
            <div v-if="liveStatus" class="ru-cli-box">
              <div class="ru-eyebrow">Live Systemd & Process Health</div>
              <div class="ru-mono">State: {{ liveStatus.state }} | Health: {{ liveStatus.health }}</div>
              <div class="ru-mono">PID: {{ liveStatus.pid ?? "Unavailable" }} | Start on Boot: {{ liveStatus.startup_enabled === null ? "Unavailable" : liveStatus.startup_enabled ? "Enabled" : "Disabled" }}</div>
              <div class="ru-mono">Active Since: {{ liveStatus.active_since ?? "Unavailable" }}</div>
            </div>
            <div>
              <button type="button" class="ru-btn ru-btn--secondary" @click="loadAppDetails">
                Refresh Status
              </button>
            </div>
          </div>

          <div v-else-if="activeTab === 'persistence'" class="ru-tab-pane">
            <div class="ru-kv-grid">
              <label class="ru-kv-label">Persistence Mode</label>
              <select v-model="persistenceMode" class="ru-select">
                <option value="rdb">RDB Snapshot</option>
                <option value="aof">AOF Append Only</option>
                <option value="none">Disabled</option>
              </select>
            </div>
          </div>

          <div v-else class="ru-tab-pane">
            <div class="ru-row-actions">
              <select v-model="logType" class="ru-select" @change="loadAppDetails">
                <option value="error">Error Log</option>
                <option value="access">Access Log</option>
                <option value="service">Service Log (journald)</option>
              </select>
              <input v-model="logSearch" type="text" class="ru-input" placeholder="Filter logs..." />
              <button type="button" class="ru-btn ru-btn--secondary" @click="loadAppDetails">Refresh</button>
            </div>
            <pre class="ru-cli-box ru-mono" style="max-height: 260px; overflow: auto; font-size: 12px;">{{ liveLogs.length > 0 ? liveLogs.join("\n") : "No log entries found." }}</pre>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.ru-modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(17, 18, 20, 0.55);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--space-4);
  z-index: 50;
}

.ru-modal {
  width: 100%;
  max-width: 860px;
  height: 540px;
  max-height: 88vh;
  border-top: 3px solid var(--color-brand-primary);
  display: flex;
  flex-direction: column;
}

.ru-modal__header {
  padding: var(--space-3) var(--space-4);
  border-bottom: 1px solid var(--color-border);
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.ru-feedback-bar {
  padding: var(--space-2) var(--space-4);
  border-bottom: 1px solid var(--color-border);
  font-size: var(--text-sm);
  color: var(--color-status-healthy);
}

.ru-modal__body {
  display: grid;
  grid-template-columns: 200px 1fr;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.ru-modal__tabs {
  display: flex;
  flex-direction: column;
  border-right: 1px solid var(--color-border);
  background: var(--color-bg-elevated);
}

.ru-modal__tab {
  text-align: left;
  padding: var(--space-3) var(--space-4);
  background: transparent;
  border: none;
  border-bottom: 1px solid var(--color-border);
  color: var(--color-text-secondary);
  cursor: pointer;
  font-size: var(--text-sm);
}

.ru-modal__tab--active {
  background: var(--color-brand-primary);
  color: var(--color-on-brand);
  font-weight: 600;
}

.ru-modal__content {
  padding: var(--space-4);
  overflow-y: auto;
}

.ru-tab-pane {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-row-actions {
  display: flex;
  gap: var(--space-2);
  flex-wrap: wrap;
}

.ru-cli-box {
  padding: var(--space-3);
  border: 1px solid var(--color-border);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.ru-kv-grid {
  display: grid;
  grid-template-columns: 180px 1fr;
  gap: var(--space-3);
  align-items: center;
}

.ru-kv-label {
  font-size: var(--text-sm);
  color: var(--color-text-muted);
}
</style>
