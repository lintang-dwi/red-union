<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useFleetStore } from "@/stores/fleet";

const props = defineProps<{ version: string }>();
const emit = defineEmits<{ close: [] }>();

type ManageTab =
  | "service"
  | "extensions"
  | "configuration"
  | "disabled_functions"
  | "optimization"
  | "session"
  | "logs";

const fleet = useFleetStore();
const activeTab = ref<ManageTab>("service");
const extSearch = ref("");
const extensionName = ref("");
const copiedPath = ref(false);
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

const maxExecutionTime = ref(300);
const memoryLimit = ref("128M");
const postMaxSize = ref("50M");
const uploadMaxFilesize = ref("50M");
const displayErrors = ref("Off");
const dateTimezone = ref("UTC");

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

const fpmMode = ref<"dynamic" | "static" | "ondemand">("dynamic");
const maxChildren = ref(50);
const startServers = ref(5);
const minSpareServers = ref(5);
const maxSpareServers = ref(20);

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
  { name: "ioncube", type: "loader", desc: "ionCube Loader for encoded PHP files" },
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

function handleKeydown(ev: KeyboardEvent): void {
  if (ev.key === "Escape") emit("close");
}

async function copyCliPath(): Promise<void> {
  try {
    await navigator.clipboard.writeText(`/usr/bin/php${props.version}`);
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
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch PHP job.";
  }
}

function addDisabledFn(): void {
  const fn = newDisabledFn.value.trim();
  if (!fn || disabledFunctions.value.includes(fn)) return;
  disabledFunctions.value.push(fn);
  newDisabledFn.value = "";
  void dispatchPhp("php.update_config", {
    version: props.version,
    settings: { disable_functions: disabledFunctions.value.join(",") },
  });
}

function removeDisabledFn(fn: string): void {
  disabledFunctions.value = disabledFunctions.value.filter((item) => item !== fn);
  void dispatchPhp("php.update_config", {
    version: props.version,
    settings: { disable_functions: disabledFunctions.value.join(",") },
  });
}

onMounted(() => window.addEventListener("keydown", handleKeydown));
onBeforeUnmount(() => window.removeEventListener("keydown", handleKeydown));
</script>

<template>
  <div
    class="ru-modal-backdrop"
    role="dialog"
    aria-modal="true"
    :aria-label="`Manage PHP ${version}`"
    @click.self="emit('close')"
  >
    <div class="ru-surface ru-modal">
      <header class="ru-modal__header">
        <span class="ru-mono"><strong>php-{{ version }} Manage</strong></span>
        <button type="button" class="ru-btn ru-btn--secondary" @click="emit('close')">
          Close
        </button>
      </header>

      <div v-if="feedback" class="ru-feedback-bar" role="status">{{ feedback }}</div>
      <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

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
          <div v-if="activeTab === 'service'" class="ru-tab-pane">
            <div class="ru-row-actions">
              <button type="button" class="ru-btn ru-btn--primary" @click="dispatchPhp('php.manage_service', { version, action: 'start' })">Start</button>
              <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchPhp('php.manage_service', { version, action: 'stop' })">Stop</button>
              <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchPhp('php.manage_service', { version, action: 'restart' })">Restart</button>
              <button type="button" class="ru-btn ru-btn--dark" @click="dispatchPhp('php.manage_service', { version, action: 'reload' })">Reload</button>
            </div>
            <div class="ru-cli-box">
              <div class="ru-eyebrow">CLI Command for PHP {{ version }}</div>
              <div class="ru-cli-box__row">
                <code class="ru-mono">/usr/bin/php{{ version }}</code>
                <button type="button" class="ru-btn ru-btn--secondary" @click="copyCliPath">
                  {{ copiedPath ? "Copied" : "Copy" }}
                </button>
              </div>
            </div>
          </div>

          <div v-else-if="activeTab === 'extensions'" class="ru-tab-pane">
            <div class="ru-row-actions">
              <input v-model="extSearch" type="text" class="ru-input" placeholder="Filter extensions..." />
              <input v-model="extensionName" type="text" class="ru-input" placeholder="Custom slug (e.g. pdo_pgsql)" />
              <button type="button" class="ru-btn ru-btn--primary" @click="dispatchPhp('php.install_extension', { version, extension: extensionName.trim() })">
                Install Custom
              </button>
            </div>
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
                  <td>{{ ext.desc }}</td>
                  <td>
                    <button type="button" class="ru-btn ru-btn--primary" @click="dispatchPhp('php.install_extension', { version, extension: ext.name })">
                      Install
                    </button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>

          <form
            v-else-if="activeTab === 'configuration'"
            class="ru-tab-pane"
            @submit.prevent="dispatchPhp('php.update_config', { version, settings: { max_execution_time: String(maxExecutionTime), memory_limit: memoryLimit, post_max_size: postMaxSize, upload_max_filesize: uploadMaxFilesize, display_errors: displayErrors, 'date.timezone': dateTimezone } })"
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
              <select v-model="displayErrors" class="ru-select">
                <option value="Off">Off</option>
                <option value="On">On</option>
              </select>
              <label class="ru-kv-label">date.timezone</label>
              <input v-model="dateTimezone" type="text" class="ru-input" />
            </div>
            <div>
              <button type="submit" class="ru-btn ru-btn--primary">Save Configuration</button>
            </div>
          </form>

          <div v-else-if="activeTab === 'disabled_functions'" class="ru-tab-pane">
            <div class="ru-row-actions">
              <input v-model="newDisabledFn" type="text" class="ru-input" placeholder="Add function to disable (e.g. exec)" />
              <button type="button" class="ru-btn ru-btn--primary" @click="addDisabledFn">Add</button>
            </div>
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
                    <button type="button" class="ru-btn ru-btn--secondary" @click="removeDisabledFn(fn)">Remove</button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>

          <form
            v-else-if="activeTab === 'optimization'"
            class="ru-tab-pane"
            @submit.prevent="dispatchPhp('php.update_config', { version, settings: { pm: fpmMode, 'pm.max_children': String(maxChildren), 'pm.start_servers': String(startServers), 'pm.min_spare_servers': String(minSpareServers), 'pm.max_spare_servers': String(maxSpareServers) } })"
          >
            <div class="ru-kv-grid">
              <label class="ru-kv-label">Running mode (pm)</label>
              <select v-model="fpmMode" class="ru-select">
                <option value="dynamic">Dynamic</option>
                <option value="static">Static</option>
                <option value="ondemand">Ondemand</option>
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

          <form
            v-else-if="activeTab === 'session'"
            class="ru-tab-pane"
            @submit.prevent="dispatchPhp('php.update_config', { version, settings: { 'session.save_handler': sessionMode, 'session.save_path': sessionMode === 'files' ? '/var/lib/php/sessions' : `tcp://${sessionHost}:${sessionPort}` } })"
          >
            <div class="ru-kv-grid">
              <label class="ru-kv-label">Storage mode</label>
              <select v-model="sessionMode" class="ru-select">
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

          <div v-else class="ru-tab-pane">
            <p class="ru-page-subtitle">FPM log path: <code class="ru-mono">/var/log/php{{ version }}-fpm.log</code></p>
            <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchPhp('php.manage_service', { version, action: 'status' })">
              Check FPM Service Status
            </button>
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

.ru-cli-box__row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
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
