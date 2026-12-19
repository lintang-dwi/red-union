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

function pct(used: number, total: number): number {
  if (total <= 0) return 0;
  return Math.min(100, Math.round((used / total) * 100));
}

function meterTone(p: number): string {
  if (p >= 90) return "ru-meter__fill--crit";
  if (p >= 75) return "ru-meter__fill--warn";
  return "";
}

onMounted(() => {
  void loadSnapshots();
});

watch(() => fleet.authToken, () => void loadSnapshots());

onBeforeUnmount(() => {
  abortCtrl?.abort();
});
</script>

<template>
  <section class="ru-page">
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Monitoring</h1>
        <p class="ru-page-subtitle">
          Fleet resource snapshots, threshold alerts, firewall rules, and storage inspection.
        </p>
      </div>
      <button type="button" class="ru-btn ru-btn--secondary" @click="loadSnapshots">
        Refresh metrics
      </button>
    </header>

    <div v-if="feedback" class="ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <section class="ru-surface ru-panel">
      <div class="ru-panel__header">
        <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Resource snapshots</h2>
      </div>

      <div v-if="snapshots.length === 0" class="ru-state-box ru-state-box--flush">
        <p class="ru-state-box__title">No monitoring snapshots recorded</p>
        <p class="ru-state-box__desc">
          Snapshots appear once the Master node is registered and enrolled Agents send RUAP heartbeats.
        </p>
      </div>

      <div v-else class="ru-table-wrap ru-table-wrap--flush">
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
                <strong>{{ s.hostname }}</strong>
                <span class="ru-badge ru-badge--role-agent ru-role-inline">{{ s.role.toUpperCase() }}</span>
              </td>
              <td>
                <div class="ru-meter">
                  <div class="ru-meter__track">
                    <div
                      class="ru-meter__fill"
                      :class="meterTone(s.cpu_usage_pct)"
                      :style="{ width: Math.min(100, s.cpu_usage_pct) + '%' }"
                    />
                  </div>
                  <span class="ru-meter__value">{{ s.cpu_usage_pct.toFixed(1) }}%</span>
                </div>
              </td>
              <td>
                <div class="ru-meter">
                  <div class="ru-meter__track">
                    <div
                      class="ru-meter__fill"
                      :class="meterTone(pct(s.memory_used_mb, s.memory_total_mb))"
                      :style="{ width: pct(s.memory_used_mb, s.memory_total_mb) + '%' }"
                    />
                  </div>
                  <span class="ru-meter__value">{{ pct(s.memory_used_mb, s.memory_total_mb) }}%</span>
                </div>
                <div class="ru-meta">{{ s.memory_used_mb }} / {{ s.memory_total_mb }} MB</div>
              </td>
              <td>
                <div class="ru-meter">
                  <div class="ru-meter__track">
                    <div
                      class="ru-meter__fill"
                      :class="meterTone(pct(s.disk_used_gb, s.disk_total_gb))"
                      :style="{ width: pct(s.disk_used_gb, s.disk_total_gb) + '%' }"
                    />
                  </div>
                  <span class="ru-meter__value">{{ pct(s.disk_used_gb, s.disk_total_gb) }}%</span>
                </div>
                <div class="ru-meta">{{ s.disk_used_gb }} / {{ s.disk_total_gb }} GB</div>
              </td>
              <td>
                <span v-if="s.alerts.length === 0" class="ru-badge ru-badge--healthy">
                  <span class="ru-badge__dot" aria-hidden="true" />
                  Healthy
                </span>
                <span v-else class="ru-badge ru-badge--critical">
                  <span class="ru-badge__dot" aria-hidden="true" />
                  {{ s.alerts.join("; ") }}
                </span>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>

    <div class="ru-grid">
      <form
        class="ru-surface ru-panel"
        @submit.prevent="dispatchInfra('firewall.allow_port', { port: fwPort, protocol: fwProtocol })"
      >
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Firewall (UFW)</h2>
        </div>
        <div class="ru-panel__body">
          <div class="ru-form-grid">
            <div class="ru-field">
              <label class="ru-field__label" for="fw-port">Port</label>
              <input id="fw-port" v-model.number="fwPort" type="number" min="1" max="65535" class="ru-input ru-mono" />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="fw-protocol">Protocol</label>
              <select id="fw-protocol" v-model="fwProtocol" class="ru-select">
                <option value="tcp">TCP</option>
                <option value="udp">UDP</option>
              </select>
            </div>
          </div>
          <div class="ru-row-actions">
            <button type="submit" class="ru-btn ru-btn--primary">Allow port</button>
            <button
              type="button"
              class="ru-btn ru-btn--secondary"
              @click="dispatchInfra('firewall.deny_port', { port: fwPort, protocol: fwProtocol })"
            >
              Deny port
            </button>
          </div>
        </div>
      </form>

      <div class="ru-surface ru-panel">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Storage &amp; Docker</h2>
        </div>
        <div class="ru-panel__body">
          <p class="ru-meta">Runs <span class="ru-mono">df -h</span> or a Docker status check on the selected node as an audited job.</p>
          <div class="ru-row-actions">
            <button
              type="button"
              class="ru-btn ru-btn--dark"
              @click="dispatchInfra('storage.inspect', {})"
            >
              Inspect storage
            </button>
            <button
              type="button"
              class="ru-btn ru-btn--secondary"
              @click="dispatchInfra('docker.status', {})"
            >
              Check Docker status
            </button>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.ru-role-inline {
  margin-left: var(--space-2);
}
</style>
