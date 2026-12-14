<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { NodeMetricSnapshot } from "@/types/api";

const fleet = useFleetStore();
const snapshots = ref<NodeMetricSnapshot[]>([]);
const fwPort = ref(443);
const fwProtocol = ref<"tcp" | "udp">("tcp");
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);
let abortCtrl: AbortController | null = null;

async function loadSnapshots(): Promise<void> {
  if (!fleet.authToken) {
    snapshots.value = [];
    return;
  }
  abortCtrl?.abort();
  abortCtrl = new AbortController();
  errorMsg.value = null;
  try {
    const body = await controlPlaneApi.getMonitoring(fleet.authToken, abortCtrl.signal);
    snapshots.value = body.snapshots;
  } catch (err) {
    if (err instanceof DOMException && err.name === "AbortError") return;
    errorMsg.value = err instanceof Error ? err.message : "Failed to load metrics.";
  }
}

async function dispatchInfra(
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
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch operation.";
  }
}

onMounted(() => {
  void loadSnapshots();
});

watch(() => fleet.authToken, () => {
  void loadSnapshots();
});

onBeforeUnmount(() => {
  abortCtrl?.abort();
});
</script>

<template>
  <section class="ru-page">
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Monitoring & Infrastructure</h1>
        <p class="ru-page-subtitle">
          Fleet resource snapshots, threshold alerts, UFW firewall rules, storage inspection, and optional Docker status.
        </p>
      </div>
      <button type="button" class="ru-btn ru-btn--secondary" @click="loadSnapshots">
        Refresh Metrics
      </button>
    </header>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <div v-if="snapshots.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No monitoring snapshots recorded</p>
      <p class="ru-state-box__desc">
        Snapshots appear once the Master node is registered and enrolled Agents send RUAP heartbeats.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Node</th>
            <th>CPU</th>
            <th>Memory</th>
            <th>Disk</th>
            <th>Alerts</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="s in snapshots" :key="s.node_id">
            <td class="ru-mono">
              <strong>{{ s.hostname }}</strong> ({{ s.role }})
            </td>
            <td class="ru-mono">{{ s.cpu_usage_pct.toFixed(1) }}%</td>
            <td class="ru-mono">{{ s.memory_used_mb }} / {{ s.memory_total_mb }} MB</td>
            <td class="ru-mono">{{ s.disk_used_gb }} / {{ s.disk_total_gb }} GB</td>
            <td>
              <span v-if="s.alerts.length === 0" class="ru-badge ru-badge--healthy">
                Healthy
              </span>
              <span v-else class="ru-badge ru-badge--critical">
                {{ s.alerts.join("; ") }}
              </span>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="ru-forms-grid">
      <form
        class="ru-surface ru-card"
        @submit.prevent="dispatchInfra('firewall.allow_port', { port: fwPort, protocol: fwProtocol })"
      >
        <h2 class="ru-section-title">Firewall (UFW)</h2>
        <div class="ru-card__row">
          <input
            v-model.number="fwPort"
            type="number"
            min="1"
            max="65535"
            class="ru-input"
            aria-label="Port"
          />
          <select v-model="fwProtocol" class="ru-input" aria-label="Protocol">
            <option value="tcp">TCP</option>
            <option value="udp">UDP</option>
          </select>
          <button type="submit" class="ru-btn ru-btn--primary">Allow Port</button>
          <button
            type="button"
            class="ru-btn ru-btn--secondary"
            @click="dispatchInfra('firewall.deny_port', { port: fwPort, protocol: fwProtocol })"
          >
            Deny Port
          </button>
        </div>
      </form>

      <div class="ru-surface ru-card">
        <h2 class="ru-section-title">Storage & Optional Docker</h2>
        <div class="ru-card__row">
          <button
            type="button"
            class="ru-btn ru-btn--dark"
            @click="dispatchInfra('storage.inspect', {})"
          >
            Inspect Storage (df -h)
          </button>
          <button
            type="button"
            class="ru-btn ru-btn--secondary"
            @click="dispatchInfra('docker.status', {})"
          >
            Check Docker Status
          </button>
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

.ru-page__header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--space-4);
  flex-wrap: wrap;
}

.ru-forms-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-4);
}

.ru-card {
  padding: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.ru-card__row {
  display: flex;
  gap: var(--space-3);
  flex-wrap: wrap;
  align-items: center;
}

.ru-input {
  min-height: 36px;
  padding: 0 var(--space-3);
  border: 1px solid var(--color-border-strong);
  border-radius: var(--radius-md);
  font-family: var(--font-sans);
  font-size: 14px;
}

.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
}

@media (max-width: 900px) {
  .ru-forms-grid {
    grid-template-columns: 1fr;
  }
}
</style>
