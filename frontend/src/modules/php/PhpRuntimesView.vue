<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";

type ManageTab =
  | "service"
  | "extensions"
  | "configuration"
  | "disabled_functions"
  | "optimization"
  | "session"
  | "logs";

const route = useRoute();
const fleet = useFleetStore();
const availablePhpVersions = ["7.4", "8.0", "8.1", "8.2", "8.3", "8.4"];
const selectedInstallVersion = ref("8.3");
const installedVersions = ref<string[]>([]);
const managedVersion = ref<string | null>(null);

async function loadInstalledPhp(): Promise<void> {
  if (!fleet.authToken) {
    installedVersions.value = [];
    return;
  }
  try {
    const data = await controlPlaneApi.getInstalledSoftware(
      fleet.authToken,
      fleet.targetNodeForAction?.id,
    );
    installedVersions.value = data.installed_php_versions;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to inspect PHP runtimes.";
  }
}
const activeTab = ref<ManageTab>("service");
const extSearch = ref("");
const extensionName = ref("");
const copiedPath = ref(false);
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

// Configuration state
const maxExecutionTime = ref(300);
const memoryLimit = ref("128M");
const postMaxSize = ref("50M");
const uploadMaxFilesize = ref("50M");
const displayErrors = ref("Off");
const dateTimezone = ref("UTC");

// Disabled functions state
const newDisabledFn = ref("");
const disabledFunctions = ref<string[]>([
  "exec",
  "system",
  "putenv",
  "chroot",
  "chgrp",
  "chown",
  "shell_exec",
  "popen",
  "proc_open",
  "pcntl_exec",
  "ini_alter",
  "ini_restore",
  "dl",
  "openlog",
  "syslog",
  "readlink",
  "symlink",
  "popepassthru",
  "passthru",
]);

// FPM Optimization state
const fpmMode = ref<"dynamic" | "static" | "ondemand">("dynamic");
const maxChildren = ref(50);
const startServers = ref(5);
const minSpareServers = ref(5);
const maxSpareServers = ref(20);

// Session state
const sessionMode = ref<"files" | "redis" | "memcached">("files");
const sessionHost = ref("127.0.0.1");
const sessionPort = ref(6379);

watch(sessionMode, (mode) => {
  if (mode === "redis") {
    sessionPort.value = 6379;
  } else if (mode === "memcached") {
    sessionPort.value = 11211;
  }
});

const knownExtensions = [
  { name: "opcache", type: "cache", desc: "Speeds up PHP execution via bytecode caching" },
  { name: "redis", type: "cache", desc: "PHP extension for Redis key-value store" },
  { name: "memcached", type: "buffer", desc: "PHP extension for Memcached" },
  { name: "imagick", type: "graphics", desc: "ImageMagick image processing" },
  { name: "apcu", type: "cache", desc: "In-memory userland object cache" },
  { name: "mbstring", type: "core", desc: "Multibyte string functions" },
  { name: "intl", type: "core", desc: "Internationalization functions" },
  { name: "gd", type: "graphics", desc: "GD image manipulation" },
];

const filteredExtensions = computed(() => {
  const q = extSearch.value.trim().toLowerCase();
  if (!q) return knownExtensions;
  return knownExtensions.filter(
    (e) => e.name.includes(q) || e.desc.toLowerCase().includes(q),
  );
});

const tabs: Array<{ id: ManageTab; label: string }> = [
  { id: "service", label: "Service" },
  { id: "extensions", label: "Install extensions" },
  { id: "configuration", label: "Configuration" },
  { id: "disabled_functions", label: "Disabled functions" },
  { id: "optimization", label: "Optimization" },
  { id: "session", label: "Session configuration" },
  { id: "logs", label: "Logs" },
];

async function installSelectedPhp(): Promise<void> {
  const version = selectedInstallVersion.value;
  await dispatchPhp("php.install_version", { version });
  void loadInstalledPhp();
}

function openManage(version: string): void {
  managedVersion.value = version;
  activeTab.value = "service";
  copiedPath.value = false;
}

function closeManage(): void {
  managedVersion.value = null;
}

function handleKeydown(ev: KeyboardEvent): void {
  if (ev.key === "Escape" && managedVersion.value) {
    closeManage();
  }
}

async function copyCliPath(version: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(`/usr/bin/php${version}`);
    copiedPath.value = true;
    setTimeout(() => {
      copiedPath.value = false;
    }, 1500);
  } catch {
    // Clipboard API unavailable.
  }
}

async function dispatchPhp(
  operation: string,
  parameters: Record<string, unknown>,
): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    errorMsg.value = "No target node selected.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fleet.dispatchJob({
      node_id: target.id,
      operation,
      parameters,
    });
    feedback.value = `Queued ${operation} (job ${res.job.id}) on ${target.hostname}.`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to queue PHP job.";
  }
}

function installExt(ext: string): void {
  if (!managedVersion.value || !ext.trim()) return;
  void dispatchPhp("php.install_extension", {
    version: managedVersion.value,
    extension: ext.trim(),
  });
}

function addDisabledFn(): void {
  const fn = newDisabledFn.value.trim();
  if (fn && !disabledFunctions.value.includes(fn)) {
    disabledFunctions.value.push(fn);
  }
  newDisabledFn.value = "";
}

function removeDisabledFn(fn: string): void {
  disabledFunctions.value = disabledFunctions.value.filter((f) => f !== fn);
}

onMounted(() => {
  window.addEventListener("keydown", handleKeydown);
  void loadInstalledPhp();
  if (typeof route.query.manage === "string" && route.query.manage.length > 0) {
    openManage(route.query.manage);
  }
});
onBeforeUnmount(() => window.removeEventListener("keydown", handleKeydown));
</script>

<template>
  <section class="ru-page">
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">PHP Runtimes</h1>
        <p class="ru-page-subtitle">
          Side-by-side PHP versions with isolated php-fpm systemd services. Click Manage on any installed instance to configure it.
        </p>
      </div>
      <div class="ru-row-actions">
        <select
          v-model="selectedInstallVersion"
          class="ru-select"
          aria-label="Select PHP version to install"
        >
          <option v-for="ver in availablePhpVersions" :key="ver" :value="ver">
            PHP {{ ver }}
          </option>
        </select>
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          @click="installSelectedPhp"
        >
          Install PHP
        </button>
      </div>
    </header>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <div v-if="installedVersions.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No PHP runtimes installed</p>
      <p class="ru-state-box__desc">
        Select a PHP version (7.4 – 8.4) above and click Install PHP to deploy an isolated php-fpm runtime.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Version</th>
            <th>FPM Service</th>
            <th>CLI Binary</th>
            <th>Config Root</th>
            <th>Action</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="ver in installedVersions" :key="ver">
            <td class="ru-mono"><strong>PHP {{ ver }}</strong></td>
            <td class="ru-mono">php{{ ver }}-fpm</td>
            <td class="ru-mono">/usr/bin/php{{ ver }}</td>
            <td class="ru-mono">/etc/php/{{ ver }}/fpm</td>
            <td>
              <div class="ru-row-actions">
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="openManage(ver)"
                >
                  Manage
                </button>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div
      v-if="managedVersion"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      :aria-label="`Manage PHP ${managedVersion}`"
      @click.self="closeManage"
    >
      <div class="ru-surface ru-modal">
        <header class="ru-modal__header">
          <span class="ru-mono"><strong>php-{{ managedVersion }} Manage</strong></span>
          <button type="button" class="ru-btn ru-btn--secondary" @click="closeManage">
            Close
          </button>
        </header>

        <div class="ru-modal__body">
          <nav class="ru-modal__tabs" aria-label="PHP instance sections">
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
            <!-- Service -->
            <div v-if="activeTab === 'service'" class="ru-tab-pane">
              <div class="ru-row-actions">
                <button
                  type="button"
                  class="ru-btn ru-btn--primary"
                  @click="dispatchPhp('php.manage_service', { version: managedVersion, action: 'start' })"
                >
                  Start
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="dispatchPhp('php.manage_service', { version: managedVersion, action: 'stop' })"
                >
                  Stop
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="dispatchPhp('php.manage_service', { version: managedVersion, action: 'restart' })"
                >
                  Restart
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--dark"
                  @click="dispatchPhp('php.manage_service', { version: managedVersion, action: 'reload' })"
                >
                  Reload
                </button>
              </div>

              <div class="ru-cli-box">
                <div class="ru-eyebrow">CLI Command for PHP {{ managedVersion }}</div>
                <div class="ru-cli-box__row">
                  <code class="ru-mono">/usr/bin/php{{ managedVersion }}</code>
                  <button
                    type="button"
                    class="ru-btn ru-btn--secondary"
                    @click="copyCliPath(managedVersion)"
                  >
                    {{ copiedPath ? "Copied" : "Copy" }}
                  </button>
                </div>
              </div>
            </div>

            <!-- Install extensions -->
            <div v-else-if="activeTab === 'extensions'" class="ru-tab-pane">
              <div class="ru-row-actions">
                <input
                  v-model="extSearch"
                  type="text"
                  class="ru-input"
                  placeholder="Filter extensions..."
                />
                <input
                  v-model="extensionName"
                  type="text"
                  class="ru-input"
                  placeholder="Custom slug (e.g. pdo_pgsql)"
                />
                <button
                  type="button"
                  class="ru-btn ru-btn--primary"
                  @click="installExt(extensionName)"
                >
                  Install Custom
                </button>
              </div>

              <div class="ru-table-wrap">
                <table class="ru-table">
                  <thead>
                    <tr>
                      <th>Name</th>
                      <th>Type</th>
                      <th>Description</th>
                      <th>Action</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="ext in filteredExtensions" :key="ext.name">
                      <td class="ru-mono">{{ ext.name }}</td>
                      <td>{{ ext.type }}</td>
                      <td class="ru-meta">{{ ext.desc }}</td>
                      <td>
                        <button
                          type="button"
                          class="ru-btn ru-btn--secondary"
                          @click="installExt(ext.name)"
                        >
                          Install
                        </button>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </div>

            <!-- Configuration -->
            <form
              v-else-if="activeTab === 'configuration'"
              class="ru-tab-pane"
              @submit.prevent="dispatchPhp('php.update_config', { version: managedVersion, memory_limit: memoryLimit, upload_max_filesize: uploadMaxFilesize, post_max_size: postMaxSize, max_execution_time: maxExecutionTime, display_errors: displayErrors, date_timezone: dateTimezone })"
            >
              <div class="ru-kv-grid">
                <label class="ru-kv-label">max_execution_time</label>
                <input v-model.number="maxExecutionTime" type="number" class="ru-input" />
                <label class="ru-kv-label">memory_limit</label>
                <input v-model="memoryLimit" type="text" class="ru-input" />
                <label class="ru-kv-label">post_max_size</label>
                <input v-model="postMaxSize" type="text" class="ru-input" />
                <label class="ru-kv-label">upload_max_filesize</label>
                <input v-model="uploadMaxFilesize" type="text" class="ru-input" />
                <label class="ru-kv-label">display_errors</label>
                <select v-model="displayErrors" class="ru-input">
                  <option value="Off">Off</option>
                  <option value="On">On</option>
                </select>
                <label class="ru-kv-label">date.timezone</label>
                <input v-model="dateTimezone" type="text" class="ru-input" />
              </div>
              <div>
                <button type="submit" class="ru-btn ru-btn--primary">Save & Reload FPM</button>
              </div>
            </form>

            <!-- Disabled functions -->
            <div v-else-if="activeTab === 'disabled_functions'" class="ru-tab-pane">
              <div class="ru-row-actions">
                <input
                  v-model="newDisabledFn"
                  type="text"
                  class="ru-input"
                  placeholder="Add function to disable (e.g. exec)"
                />
                <button type="button" class="ru-btn ru-btn--primary" @click="addDisabledFn">
                  Add
                </button>
              </div>
              <div class="ru-table-wrap">
                <table class="ru-table">
                  <thead>
                    <tr>
                      <th>Function</th>
                      <th>Action</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="fn in disabledFunctions" :key="fn">
                      <td class="ru-mono">{{ fn }}</td>
                      <td>
                        <button
                          type="button"
                          class="ru-btn ru-btn--secondary"
                          @click="removeDisabledFn(fn)"
                        >
                          Remove
                        </button>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </div>

            <!-- Optimization -->
            <form
              v-else-if="activeTab === 'optimization'"
              class="ru-tab-pane"
              @submit.prevent="dispatchPhp('php.update_config', { version: managedVersion, memory_limit: memoryLimit, upload_max_filesize: uploadMaxFilesize, post_max_size: postMaxSize, max_execution_time: maxExecutionTime, display_errors: displayErrors, date_timezone: dateTimezone })"
            >
              <div class="ru-kv-grid">
                <label class="ru-kv-label">Running mode (pm)</label>
                <select v-model="fpmMode" class="ru-input">
                  <option value="dynamic">Dynamic</option>
                  <option value="static">Static</option>
                  <option value="ondemand">OnDemand</option>
                </select>
                <label class="ru-kv-label">pm.max_children</label>
                <input v-model.number="maxChildren" type="number" class="ru-input" />
                <label class="ru-kv-label">pm.start_servers</label>
                <input v-model.number="startServers" type="number" class="ru-input" />
                <label class="ru-kv-label">pm.min_spare_servers</label>
                <input v-model.number="minSpareServers" type="number" class="ru-input" />
                <label class="ru-kv-label">pm.max_spare_servers</label>
                <input v-model.number="maxSpareServers" type="number" class="ru-input" />
              </div>
              <div>
                <button type="submit" class="ru-btn ru-btn--primary">Apply & Reload FPM</button>
              </div>
            </form>

            <!-- Session configuration -->
            <form
              v-else-if="activeTab === 'session'"
              class="ru-tab-pane"
              @submit.prevent="dispatchPhp('php.update_config', { version: managedVersion, settings: { 'session.save_handler': sessionMode, 'session.save_path': sessionMode === 'files' ? '/var/lib/php/sessions' : `tcp://${sessionHost}:${sessionPort}` } })"
            >
              <div class="ru-kv-grid">
                <label class="ru-kv-label">Storage mode</label>
                <select v-model="sessionMode" class="ru-input">
                  <option value="files">files</option>
                  <option value="redis">redis</option>
                  <option value="memcached">memcached</option>
                </select>
                <label class="ru-kv-label">IP address</label>
                <input v-model="sessionHost" type="text" class="ru-input" />
                <label class="ru-kv-label">Port</label>
                <input v-model.number="sessionPort" type="number" class="ru-input" />
              </div>
              <div>
                <button type="submit" class="ru-btn ru-btn--primary">Save Session Config</button>
              </div>
            </form>

            <!-- Logs -->
            <div v-else class="ru-tab-pane">
              <div class="ru-row-actions">
                <span class="ru-eyebrow">PHP-FPM Log Path</span>
                <button
                  type="button"
                  class="ru-btn"
                  @click="dispatchPhp('php.read_logs', { version: managedVersion, lines: 100 })"
                >
                  Fetch Recent Logs
                </button>
              </div>
              <pre class="ru-log-box">/var/log/php{{ managedVersion }}-fpm.log</pre>
            </div>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-row-actions {
  display: flex;
  gap: var(--space-2);
  flex-wrap: wrap;
}

.ru-modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.65);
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

.ru-modal__body {
  display: grid;
  grid-template-columns: 200px 1fr;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.ru-modal__tabs {
  background: var(--color-chrome-bg);
  border-right: 1px solid var(--color-border);
  display: flex;
  flex-direction: column;
}

.ru-modal__tab {
  padding: 12px var(--space-4);
  text-align: left;
  background: transparent;
  border: none;
  border-bottom: 1px solid var(--color-chrome-border);
  color: var(--color-text-muted);
  font-family: var(--font-sans);
  font-size: 13px;
  cursor: pointer;
}

.ru-modal__tab--active {
  background: var(--color-brand-primary);
  color: #ffffff;
  font-weight: 600;
}

.ru-modal__content {
  padding: var(--space-5);
  overflow-y: auto;
}

.ru-tab-pane {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-kv-grid {
  display: grid;
  grid-template-columns: 180px 1fr;
  gap: var(--space-3);
  align-items: center;
}

.ru-kv-label {
  font-family: var(--font-mono);
  font-size: 13px;
  color: var(--color-text-secondary);
}

.ru-cli-box {
  padding: var(--space-3) var(--space-4);
  background: var(--color-surface-subtle);
  border: 1px solid var(--color-border);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.ru-cli-box__row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.ru-log-box {
  margin: 0;
  padding: var(--space-4);
  background: var(--color-chrome-bg);
  border: 1px solid var(--color-border);
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--color-text-primary);
}

.ru-input {
  min-height: 36px;
  padding: 0 var(--space-3);
  border: 1px solid var(--color-border-strong);
  border-radius: var(--radius-md);
  background: var(--color-surface-subtle);
  color: var(--color-text-primary);
  font-family: var(--font-sans);
  font-size: 14px;
}

.ru-meta {
  margin: 0;
  font-size: 13px;
  color: var(--color-text-muted);
}

.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
}

@media (max-width: 700px) {
  .ru-modal__body {
    grid-template-columns: 1fr;
  }
  .ru-modal__tabs {
    border-right: none;
    border-bottom: 1px solid var(--color-border);
  }
  .ru-kv-grid {
    grid-template-columns: 1fr;
  }
}
</style>
