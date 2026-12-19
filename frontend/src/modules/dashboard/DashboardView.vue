<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { RouterLink } from "vue-router";
import { Activity, AlertTriangle, Database, Globe, Server } from "lucide-vue-next";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { NodeMetricSnapshot } from "@/types/api";

const fleet = useFleetStore();
const snapshots = ref<NodeMetricSnapshot[]>([]);
let metricsAbort: AbortController | null = null;

async function fetchMetrics(): Promise<void> {
  if (!fleet.authToken) {
    snapshots.value = [];
    return;
  }
  metricsAbort?.abort();
  metricsAbort = new AbortController();
  try {
    const body = await controlPlaneApi.getMonitoring(fleet.authToken, metricsAbort.signal);
    snapshots.value = body.snapshots;
  } catch (err) {
    if (err instanceof DOMException && err.name === "AbortError") return;
  }
}

const metricsByNode = computed(() => {
  const map = new Map<string, NodeMetricSnapshot>();
  for (const s of snapshots.value) {
    map.set(s.node_id, s);
  }
  return map;
});

function pct(used: number, total: number): number {
  if (total <= 0) return 0;
  return Math.min(100, Math.round((used / total) * 100));
}

function meterTone(p: number): string {
  if (p >= 90) return "ru-meter__fill--crit";
  if (p >= 75) return "ru-meter__fill--warn";
  return "";
}

const criticalAlerts = computed(
  () => snapshots.value.reduce((acc, s) => acc + s.alerts.length, 0),
);

const activeJobs = computed(() =>
  fleet.filteredJobs.filter((j) =>
    ["queued", "dispatched", "running", "waiting_retry"].includes(j.state),
  ),
);

const recentJobs = computed(() => fleet.filteredJobs.slice(0, 6));

onMounted(() => {
  void fetchMetrics();
  if (fleet.authToken) {
    void fleet.loadAuditEvents();
  }
});

watch(() => fleet.authToken, () => void fetchMetrics());

onBeforeUnmount(() => {
  metricsAbort?.abort();
});
</script>

<template>
  <section class="ru-page">
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Dashboard</h1>
        <p class="ru-page-subtitle">
          Fleet health, resource telemetry, and operational activity across your nodes.
        </p>
      </div>
    </header>

    <div class="ru-kpi-grid">
      <div class="ru-surface ru-kpi-card">
        <div class="ru-kpi-icon"><Server :size="18" aria-hidden="true" /></div>
        <div class="ru-kpi-body">
          <div class="ru-kpi-label">Total Nodes</div>
          <div class="ru-kpi-value">{{ fleet.nodes.length }}</div>
          <div class="ru-kpi-sub">{{ fleet.onlineNodesCount }} online</div>
        </div>
      </div>

      <div class="ru-surface ru-kpi-card">
        <div class="ru-kpi-icon"><Activity :size="18" aria-hidden="true" /></div>
        <div class="ru-kpi-body">
          <div class="ru-kpi-label">Active Jobs</div>
          <div class="ru-kpi-value">{{ activeJobs.length }}</div>
          <div class="ru-kpi-sub">queued / running / retry</div>
        </div>
      </div>

      <div class="ru-surface ru-kpi-card" :class="{ 'ru-kpi-card--critical': criticalAlerts > 0 }">
        <div class="ru-kpi-icon"><AlertTriangle :size="18" aria-hidden="true" /></div>
        <div class="ru-kpi-body">
          <div class="ru-kpi-label">Alerts</div>
          <div class="ru-kpi-value">{{ criticalAlerts }}</div>
          <div class="ru-kpi-sub">resource threshold alerts</div>
        </div>
      </div>

      <div class="ru-surface ru-kpi-card ru-kpi-card--active">
        <div class="ru-kpi-icon"><Globe :size="18" aria-hidden="true" /></div>
        <div class="ru-kpi-body">
          <div class="ru-kpi-label">Websites</div>
          <div class="ru-kpi-value">{{ fleet.websites.length }}</div>
          <div class="ru-kpi-sub">
            {{ fleet.manifests.length }} software manifests
            <Database :size="12" aria-hidden="true" style="vertical-align: -1px" />
          </div>
        </div>
      </div>
    </div>

    <section class="ru-surface ru-panel">
      <div class="ru-panel__header">
        <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Servers</h2>
        <RouterLink to="/servers" class="ru-link">View all →</RouterLink>
      </div>

      <div v-if="fleet.nodes.length === 0" class="ru-state-box ru-panel__body">
        <p class="ru-state-box__title">No servers registered</p>
        <p class="ru-state-box__desc">
          Start the Control Plane to auto-register the Master local node, or enroll an Agent from the Servers page.
        </p>
      </div>

      <div v-else class="ru-table-wrap ru-table-wrap--flush">
        <table class="ru-table">
          <thead>
            <tr>
              <th>Hostname</th>
              <th>Role</th>
              <th>OS</th>
              <th>CPU</th>
              <th>Memory</th>
              <th>Disk</th>
              <th>Status</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="node in fleet.nodes" :key="node.id">
              <td class="ru-mono"><strong>{{ node.hostname }}</strong></td>
              <td>
                <span
                  class="ru-badge"
                  :class="node.role === 'master' ? 'ru-badge--role-master' : 'ru-badge--role-agent'"
                >
                  {{ node.role.toUpperCase() }}
                </span>
              </td>
              <td class="ru-meta">{{ node.os_name }} {{ node.os_version }}</td>
              <td>
                <div v-if="metricsByNode.get(node.id)" class="ru-meter">
                  <div class="ru-meter__track">
                    <div
                      class="ru-meter__fill"
                      :class="meterTone(metricsByNode.get(node.id)!.cpu_usage_pct)"
                      :style="{ width: Math.min(100, metricsByNode.get(node.id)!.cpu_usage_pct) + '%' }"
                    />
                  </div>
                  <span class="ru-meter__value">
                    {{ metricsByNode.get(node.id)!.cpu_usage_pct.toFixed(1) }}%
                  </span>
                </div>
                <span v-else class="ru-meta">No data</span>
              </td>
              <td>
                <div v-if="metricsByNode.get(node.id)" class="ru-meter">
                  <div class="ru-meter__track">
                    <div
                      class="ru-meter__fill"
                      :class="meterTone(pct(metricsByNode.get(node.id)!.memory_used_mb, metricsByNode.get(node.id)!.memory_total_mb))"
                      :style="{ width: pct(metricsByNode.get(node.id)!.memory_used_mb, metricsByNode.get(node.id)!.memory_total_mb) + '%' }"
                    />
                  </div>
                  <span class="ru-meter__value">
                    {{ pct(metricsByNode.get(node.id)!.memory_used_mb, metricsByNode.get(node.id)!.memory_total_mb) }}%
                  </span>
                </div>
                <span v-else class="ru-meta">No data</span>
              </td>
              <td>
                <div v-if="metricsByNode.get(node.id)" class="ru-meter">
                  <div class="ru-meter__track">
                    <div
                      class="ru-meter__fill"
                      :class="meterTone(pct(metricsByNode.get(node.id)!.disk_used_gb, metricsByNode.get(node.id)!.disk_total_gb))"
                      :style="{ width: pct(metricsByNode.get(node.id)!.disk_used_gb, metricsByNode.get(node.id)!.disk_total_gb) + '%' }"
                    />
                  </div>
                  <span class="ru-meter__value">
                    {{ pct(metricsByNode.get(node.id)!.disk_used_gb, metricsByNode.get(node.id)!.disk_total_gb) }}%
                  </span>
                </div>
                <span v-else class="ru-meta">No data</span>
              </td>
              <td>
                <span
                  class="ru-badge"
                  :class="
                    node.status === 'online'
                      ? 'ru-badge--healthy'
                      : node.status === 'degraded'
                        ? 'ru-badge--warning'
                        : 'ru-badge--critical'
                  "
                >
                  <span class="ru-badge__dot" aria-hidden="true" />
                  {{ node.status }}
                </span>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>

    <div class="ru-grid">
      <section class="ru-surface ru-panel">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Active Jobs</h2>
          <RouterLink to="/jobs" class="ru-link">View all →</RouterLink>
        </div>
        <div class="ru-list">
          <div v-if="activeJobs.length === 0" class="ru-list__row">
            <span class="ru-meta">No jobs currently queued or running.</span>
          </div>
          <div v-for="job in activeJobs.slice(0, 5)" :key="job.id" class="ru-list__row">
            <div>
              <div class="ru-mono"><strong>{{ job.operation }}</strong></div>
              <div class="ru-meta">{{ job.actor }} · {{ job.created_at }}</div>
            </div>
            <span class="ru-badge">
              <span class="ru-spinner" aria-hidden="true" />
              {{ job.state }}
            </span>
          </div>
        </div>
      </section>

      <section class="ru-surface ru-panel">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Recent Activity</h2>
          <RouterLink to="/jobs" class="ru-link">View all →</RouterLink>
        </div>
        <div class="ru-list">
          <div v-if="recentJobs.length === 0" class="ru-list__row">
            <span class="ru-meta">No operational jobs recorded yet.</span>
          </div>
          <div v-for="job in recentJobs" :key="job.id" class="ru-list__row">
            <div>
              <div class="ru-mono"><strong>{{ job.operation }}</strong></div>
              <div class="ru-meta">{{ job.actor }} · {{ job.created_at }}</div>
            </div>
            <span
              class="ru-badge"
              :class="
                job.state === 'succeeded'
                  ? 'ru-badge--healthy'
                  : job.state === 'failed'
                    ? 'ru-badge--critical'
                    : job.state === 'waiting_retry'
                      ? 'ru-badge--warning'
                      : ''
              "
            >
              {{ job.state }}
            </span>
          </div>
        </div>
      </section>
    </div>
  </section>
</template>
