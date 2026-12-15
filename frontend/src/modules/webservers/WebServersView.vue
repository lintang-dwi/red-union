<script setup lang="ts">
import { computed, ref } from "vue";
import RuAlert from "@/components/ui/RuAlert.vue";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);
const activeJobId = ref<string | null>(null);
const serverBlockName = ref("");
const apacheVhostName = ref("");
const apacheServerName = ref("");
const apacheListenPort = ref(80);
const apacheDocRoot = ref("/var/www/");
const apachePhpSocket = ref("");

function submitDeleteApacheVhost(): void {
  const name = apacheVhostName.value.trim();
  if (!name) return;
  if (!window.confirm(`Delete managed Apache vhost '${name}'? Document root will not be deleted.`)) {
    return;
  }
  void runWebAction("apache.vhost_delete", { name });
}
const activeJob = computed(() =>
  activeJobId.value ? fleet.jobs.find((j) => j.id === activeJobId.value) ?? null : null,
);
const isLiveJobRunning = computed(
  () =>
    activeJob.value !== null &&
    (activeJob.value.state === "queued" ||
      activeJob.value.state === "dispatched" ||
      activeJob.value.state === "running"),
);

const engines: Array<{ id: "nginx" | "apache"; name: string; testCmd: string }> = [
  { id: "nginx", name: "Nginx", testCmd: "nginx -t" },
  { id: "apache", name: "Apache HTTP Server", testCmd: "apache2ctl configtest" },
];

async function runWebAction(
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
    activeJobId.value = res.job.id;
    feedback.value = `Queued ${operation} (job ${res.job.id}) on ${target.hostname}.`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch web server job.";
  }
}
</script>

<template>
  <section class="ru-page">
    <RuPageHeader
      title="Web Servers"
      subtitle="Manage Nginx (MVP) and Apache adapters. Reloads automatically validate configuration first and preserve the last known-good config on failure."
    />

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">
      <span v-if="isLiveJobRunning" class="ru-spinner" aria-hidden="true" />
      <span>
        {{ feedback }}
        <template v-if="activeJob"> — Status: <strong>{{ activeJob.state }}</strong></template>
      </span>
    </div>
    <RuAlert variant="error" :message="errorMsg" />

    <div class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Engine</th>
            <th>Validation Command</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="eng in engines" :key="eng.id">
            <td><strong>{{ eng.name }}</strong></td>
            <td class="ru-mono">{{ eng.testCmd }}</td>
            <td>
              <div class="ru-row-actions">
                <button
                  type="button"
                  class="ru-btn ru-btn--primary"
                  @click="runWebAction('webserver.install', { engine: eng.id })"
                >
                  Install
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="runWebAction('webserver.test_config', { engine: eng.id })"
                >
                  Test Config
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="runWebAction('webserver.manage_service', { engine: eng.id, action: 'reload' })"
                >
                  Safe Reload
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--dark"
                  @click="runWebAction('webserver.manage_service', { engine: eng.id, action: 'status' })"
                >
                  Check Status
                </button>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="ru-surface ru-card">
      <h2 class="ru-section-title">Nginx Server Block Control</h2>
      <div class="ru-actions-row">
        <input
          v-model="serverBlockName"
          type="text"
          class="ru-input"
          placeholder="Managed server block name (e.g. app)"
        />
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="isLiveJobRunning || !serverBlockName.trim()"
          @click="runWebAction('webserver.enable_server_block', { name: serverBlockName.trim() })"
        >
          Enable
        </button>
        <button
          type="button"
          class="ru-btn ru-btn--secondary"
          :disabled="isLiveJobRunning || !serverBlockName.trim()"
          @click="runWebAction('webserver.disable_server_block', { name: serverBlockName.trim() })"
        >
          Disable
        </button>
      </div>
    </div>

    <div class="ru-surface ru-card">
      <h2 class="ru-section-title">Apache Virtual Host Control</h2>
      <div class="ru-actions-row">
        <input
          v-model="apacheVhostName"
          type="text"
          class="ru-input"
          placeholder="Managed vhost name (e.g. site_a)"
        />
        <input
          v-model="apacheServerName"
          type="text"
          class="ru-input"
          placeholder="ServerName (e.g. site-a.example.com)"
        />
        <input
          v-model.number="apacheListenPort"
          type="number"
          min="1"
          max="65535"
          class="ru-input"
          placeholder="Port (80)"
        />
        <input
          v-model="apacheDocRoot"
          type="text"
          class="ru-input"
          placeholder="DocumentRoot (/var/www/site_a)"
        />
        <input
          v-model="apachePhpSocket"
          type="text"
          class="ru-input"
          placeholder="Optional PHP-FPM socket (/run/php/php8.3-fpm.sock)"
        />
      </div>
      <div class="ru-actions-row">
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="isLiveJobRunning || !apacheVhostName.trim() || !apacheServerName.trim()"
          @click="runWebAction('apache.vhost_upsert', {
            name: apacheVhostName.trim(),
            server_name: apacheServerName.trim(),
            listen_port: apacheListenPort || 80,
            document_root: apacheDocRoot.trim(),
            php_fpm_socket: apachePhpSocket.trim() || null,
          })"
        >
          Save VHost
        </button>
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="isLiveJobRunning || !apacheVhostName.trim()"
          @click="runWebAction('apache.vhost_enable', { name: apacheVhostName.trim() })"
        >
          Enable
        </button>
        <button
          type="button"
          class="ru-btn ru-btn--secondary"
          :disabled="isLiveJobRunning || !apacheVhostName.trim()"
          @click="runWebAction('apache.vhost_disable', { name: apacheVhostName.trim() })"
        >
          Disable
        </button>
        <button
          type="button"
          class="ru-btn ru-btn--ghost"
          :disabled="isLiveJobRunning || !apacheVhostName.trim()"
          @click="submitDeleteApacheVhost"
        >
          Delete
        </button>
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

.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
}
</style>
