<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { RouterLink } from "vue-router";
import { Activity, Cpu, Globe, HardDrive, Server } from "lucide-vue-next";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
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

const primaryNode = computed(() => fleet.targetNodeForAction ?? fleet.nodes[0] ?? null);
const primaryMetrics = computed(() =>
  primaryNode.value ? metricsByNode.value.get(primaryNode.value.id) ?? null : null,
);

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

const recentJobs = computed(() => fleet.filteredJobs.slice(0, 5));

const fleetHeadline = computed(() => {
  if (fleet.nodes.length === 0) return "Fleet awaiting registration";
  if (fleet.onlineNodesCount === fleet.nodes.length) return "Your fleet is online";
  return "Fleet requires attention";
});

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
    <RuPageHeader
      :title="fleetHeadline"
      subtitle="Fleet health, resource telemetry, and operational activity across your nodes."
    >
      <div class="ru-chips">
        <span v-if="primaryNode" class="ru-chip">
          <span
            class="ru-chip__dot"
            :class="primaryNode.status === 'online' ? '' : 'ru-chip__dot--warn'"
            aria-hidden="true"
          />
          <span class="ru-mono">{{ primaryNode.hostname }}</span>
        </span>
        <span v-if="primaryNode" class="ru-chip">
          {{ primaryNode.os_name }} {{ primaryNode.os_version }}
        </span>
        <span class="ru-chip">
          <span
            class="ru-chip__dot"
            :class="fleet.sseConnected ? '' : 'ru-chip__dot--warn'"
            aria-hidden="true"
          />
          {{ fleet.sseConnected ? "SSE Live" : "SSE Reconnecting" }}
        </span>
      </div>
    </RuPageHeader>

    <div class="ru-bento-4">
      <div class="ru-tile ru-tile--hero">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Fleet Nodes</span>
          <span class="ru-tile__icon" aria-hidden="true"><Server :size="16" /></span>
        </div>
        <div class="ru-tile__value">
          {{ fleet.onlineNodesCount }}<span class="ru-tile-dim"> / {{ fleet.nodes.length }}</span>
        </div>
        <div class="ru-tile__sub">Master local + enrolled RUAP agents</div>
      </div>

      <div class="ru-tile ru-tile--accent">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">CPU · Primary</span>
          <span class="ru-tile__icon" aria-hidden="true"><Cpu :size="16" /></span>
        </div>
        <div class="ru-tile__value">
          {{ primaryMetrics ? `${primaryMetrics.cpu_usage_pct.toFixed(1)}%` : "—" }}
        </div>
        <div class="ru-tile__meter">
          <div v-if="primaryMetrics" class="ru-meter__track">
            <div
              class="ru-meter__fill"
              :class="meterTone(primaryMetrics.cpu_usage_pct)"
              :style="{ width: Math.min(100, primaryMetrics.cpu_usage_pct) + '%' }"
            />
          </div>
          <span class="ru-meta">{{ primaryNode?.hostname ?? "No node" }}</span>
        </div>
      </div>

      <div class="ru-tile">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Memory &amp; Disk</span>
          <span class="ru-tile__icon" aria-hidden="true"><HardDrive :size="16" /></span>
        </div>
        <div class="ru-tile__value">
          {{
            primaryMetrics
              ? `${pct(primaryMetrics.memory_used_mb, primaryMetrics.memory_total_mb)}%`
              : "—"
          }}
        </div>
        <div class="ru-tile__meter">
          <div v-if="primaryMetrics" class="ru-meter__track">
            <div
              class="ru-meter__fill"
              :class="meterTone(pct(primaryMetrics.memory_used_mb, primaryMetrics.memory_total_mb))"
              :style="{
                width: pct(primaryMetrics.memory_used_mb, primaryMetrics.memory_total_mb) + '%',
              }"
            />
          </div>
          <span class="ru-meta">
            {{
              primaryMetrics
                ? `RAM ${primaryMetrics.memory_used_mb}/${primaryMetrics.memory_total_mb} MB · Disk ${pct(primaryMetrics.disk_used_gb, primaryMetrics.disk_total_gb)}%`
                : "Awaiting telemetry"
            }}
          </span>
        </div>
      </div>

      <div class="ru-tile" :class="{ 'ru-tile--alert': criticalAlerts > 0 }">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Websites &amp; Jobs</span>
          <span class="ru-tile__icon" aria-hidden="true">
            <Globe v-if="criticalAlerts === 0" :size="16" />
            <Activity v-else :size="16" />
          </span>
        </div>
        <div class="ru-tile__value">{{ fleet.websites.length }}</div>
        <div class="ru-tile__sub">
          {{ activeJobs.length }} active jobs · {{ criticalAlerts }} alerts
        </div>
      </div>
    </div>

    <section class="ru-surface ru-panel">
      <div class="ru-panel__header">
        <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Servers</h2>
        <RouterLink to="/servers" class="ru-link">View all →</RouterLink>
      </div>

      <div v-if="fleet.nodes.length === 0" class="ru-state-box ru-state-box--flush">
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

    <div class="ru-grid ru-grid--wide-left">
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
              <span
                v-if="['queued', 'dispatched', 'running'].includes(job.state)"
                class="ru-spinner"
                aria-hidden="true"
              />
              {{ job.state }}
            </span>
          </div>
        </div>
      </section>

      <section class="ru-surface ru-panel">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Quick Access</h2>
          <span class="ru-meta">{{ fleet.manifests.length }} manifests</span>
        </div>
        <div class="ru-panel__body">
          <div class="ru-quick-list">
            <RouterLink to="/websites" class="ru-quick-link">
              <span>Websites &amp; Vhosts</span>
              <span class="ru-quick-link__arrow" aria-hidden="true">→</span>
            </RouterLink>
            <RouterLink to="/software-center" class="ru-quick-link">
              <span>Software Center</span>
              <span class="ru-quick-link__arrow" aria-hidden="true">→</span>
            </RouterLink>
            <RouterLink to="/databases" class="ru-quick-link">
              <span>Databases &amp; Redis</span>
              <span class="ru-quick-link__arrow" aria-hidden="true">→</span>
            </RouterLink>
            <RouterLink to="/files" class="ru-quick-link">
              <span>File Manager</span>
              <span class="ru-quick-link__arrow" aria-hidden="true">→</span>
            </RouterLink>
          </div>
        </div>
      </section>
    </div>
  </section>
</template>

<style scoped>
.ru-tile-dim {
  font-size: 22px;
  font-weight: 600;
  opacity: 0.78;
}
</style>
