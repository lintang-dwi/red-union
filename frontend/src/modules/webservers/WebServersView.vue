<script setup lang="ts">
import { computed, ref } from "vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);
const activeJobId = ref<string | null>(null);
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
    <header>
      <h1 class="ru-page-title">Web Servers</h1>
      <p class="ru-page-subtitle">
        Manage Nginx (MVP) and Apache adapters. Reloads automatically validate configuration first and preserve the last known-good config on failure.
      </p>
    </header>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">
      <span v-if="isLiveJobRunning" class="ru-spinner" aria-hidden="true" />
      <span>
        {{ feedback }}
        <template v-if="activeJob"> — Status: <strong>{{ activeJob.state }}</strong></template>
      </span>
    </div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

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
