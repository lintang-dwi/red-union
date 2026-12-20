<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Activity, AlertTriangle, Cpu, Globe, HardDrive, Layers, MemoryStick, Server } from "lucide-vue-next";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { NodeMetricSnapshot } from "@/types/api";

const fleet = useFleetStore();
const snapshots = ref<NodeMetricSnapshot[]>([]);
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

function pct(used: number, total: number): number {
  if (total <= 0) return 0;
  return Math.min(100, Math.round((used / total) * 100));
}

function meterTone(p: number): string {
  if (p >= 90) return "ru-meter__fill--crit";
  if (p >= 75) return "ru-meter__fill--warn";
  return "";
}

const peakCpu = computed(() => {
  if (snapshots.value.length === 0) return null;
  return Math.max(...snapshots.value.map((s) => s.cpu_usage_pct));
});

const avgMemoryPct = computed(() => {
  if (snapshots.value.length === 0) return null;
  const total = snapshots.value.reduce(
    (sum, s) => sum + pct(s.memory_used_mb, s.memory_total_mb),
    0,
  );
  return Math.round(total / snapshots.value.length);
});

const totalMemUsedMb = computed(() =>
  snapshots.value.reduce((sum, s) => sum + s.memory_used_mb, 0),
);
const totalMemMb = computed(() =>
  snapshots.value.reduce((sum, s) => sum + s.memory_total_mb, 0),
);
const totalDiskUsedGb = computed(() =>
  snapshots.value.reduce((sum, s) => sum + s.disk_used_gb, 0),
);
const totalDiskGb = computed(() =>
  snapshots.value.reduce((sum, s) => sum + s.disk_total_gb, 0),
);
const avgDiskPct = computed(() => pct(totalDiskUsedGb.value, totalDiskGb.value));

const totalAlerts = computed(() =>
  snapshots.value.reduce((acc, s) => acc + s.alerts.length, 0),
);

const onlineNodes = computed(() =>
  fleet.nodes.filter((n) => n.status === "online").length,
);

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
    <RuPageHeader
      title="Monitoring"
      subtitle="Live fleet summary cards across CPU, memory, disk, websites, jobs, and node health."
    >
      <div class="ru-chips">
        <span class="ru-chip">
          <span class="ru-chip__dot ru-chip__dot--ok" aria-hidden="true" />
          {{ onlineNodes }}/{{ fleet.nodes.length }} nodes online
        </span>
      </div>
    </RuPageHeader>

    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <!-- Asymmetric Josjis-style bento summary cards -->
    <div class="ru-bento-monitoring">
      <!-- Tall hero card (1 col x 2 rows) -->
      <div class="ru-tile ru-tile--accent ru-bento-card ru-bento-tall">
        <div class="ru-tile__top">
          <span class="ru-tile__label">Peak CPU Load</span>
          <Cpu :size="18" class="ru-tile__icon" aria-hidden="true" />
        </div>
        <div class="ru-tile__value" style="font-size:2.4rem;margin-top:auto;">
          {{ peakCpu !== null ? `${peakCpu.toFixed(1)}%` : "—" }}
        </div>
        <p class="ru-tile__sub">Highest CPU utilization across {{ snapshots.length }} reporting node(s)</p>
        <div class="ru-meter" style="margin-top:12px;">
          <div
            class="ru-meter__fill"
            :style="{ width: `${Math.min(100, peakCpu ?? 0)}%`, background: '#ffffff' }"
          />
        </div>
      </div>

      <!-- Wide RAM card (2 cols) -->
      <div class="ru-tile ru-bento-card ru-bento-wide">
        <div class="ru-tile__top">
          <span class="ru-tile__label">Fleet Memory (RAM)</span>
          <MemoryStick :size="18" class="ru-tile__icon" aria-hidden="true" />
        </div>
        <div class="ru-tile__value">{{ avgMemoryPct !== null ? `${avgMemoryPct}%` : "—" }}</div>
        <p class="ru-tile__sub ru-mono">{{ totalMemUsedMb }} / {{ totalMemMb }} MB allocated</p>
        <div class="ru-meter" style="margin-top:10px;">
          <div
            class="ru-meter__fill"
            :class="meterTone(avgMemoryPct ?? 0)"
            :style="{ width: `${avgMemoryPct ?? 0}%` }"
          />
        </div>
      </div>

      <!-- Compact 1x1 cards -->
      <div class="ru-tile ru-bento-card">
        <div class="ru-tile__top">
          <span class="ru-tile__label">Storage (Disk)</span>
          <HardDrive :size="16" class="ru-tile__icon" aria-hidden="true" />
        </div>
        <div class="ru-tile__value">{{ totalDiskGb > 0 ? `${avgDiskPct}%` : "—" }}</div>
        <p class="ru-tile__sub ru-mono">{{ totalDiskUsedGb }} / {{ totalDiskGb }} GB</p>
      </div>

      <div class="ru-tile ru-bento-card">
        <div class="ru-tile__top">
          <span class="ru-tile__label">Websites</span>
          <Globe :size="16" class="ru-tile__icon" aria-hidden="true" />
        </div>
        <div class="ru-tile__value">{{ fleet.websites.length }}</div>
        <p class="ru-tile__sub">Provisioned sites</p>
      </div>

      <div class="ru-tile ru-bento-card">
        <div class="ru-tile__top">
          <span class="ru-tile__label">Active Jobs</span>
          <Layers :size="16" class="ru-tile__icon" aria-hidden="true" />
        </div>
        <div class="ru-tile__value">{{ fleet.activeJobsCount }}</div>
        <p class="ru-tile__sub">Running / queued</p>
      </div>

      <div class="ru-tile ru-bento-card">
        <div class="ru-tile__top">
          <span class="ru-tile__label">Alerts</span>
          <AlertTriangle :size="16" class="ru-tile__icon" aria-hidden="true" />
        </div>
        <div class="ru-tile__value">{{ totalAlerts }}</div>
        <p class="ru-tile__sub">{{ totalAlerts === 0 ? "All nodes healthy" : "Requires attention" }}</p>
      </div>
    </div>

    <!-- Per-node resource summary -->
    <div class="ru-surface ru-panel">
      <div class="ru-panel__header">
        <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Node Resource Snapshots</h2>
      </div>
      <div class="ru-table-wrap">
        <table class="ru-table">
          <thead>
            <tr>
              <th>Node</th>
              <th>CPU</th>
              <th>Memory</th>
              <th>Disk</th>
              <th>Status</th>
            </tr>
          </thead>
          <tbody>
            <tr v-if="snapshots.length === 0">
              <td colspan="5" style="text-align:center;padding:24px;color:var(--color-text-muted);">
                No telemetry snapshots available yet.
              </td>
            </tr>
            <tr v-for="snap in snapshots" :key="snap.node_id">
              <td class="ru-mono">
                <Server :size="14" style="vertical-align:middle;margin-right:6px;" aria-hidden="true" />
                {{ snap.hostname }}
              </td>
              <td class="ru-mono">{{ snap.cpu_usage_pct.toFixed(1) }}%</td>
              <td class="ru-mono">{{ snap.memory_used_mb }} / {{ snap.memory_total_mb }} MB ({{ pct(snap.memory_used_mb, snap.memory_total_mb) }}%)</td>
              <td class="ru-mono">{{ snap.disk_used_gb }} / {{ snap.disk_total_gb }} GB ({{ pct(snap.disk_used_gb, snap.disk_total_gb) }}%)</td>
              <td>
                <span class="ru-badge" :class="snap.alerts.length === 0 ? 'ru-badge--ok' : 'ru-badge--warn'">
                  <Activity :size="12" aria-hidden="true" />
                  {{ snap.alerts.length === 0 ? "Healthy" : `${snap.alerts.length} alert(s)` }}
                </span>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </section>
</template>

<style scoped>
.ru-bento-monitoring {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  grid-auto-rows: minmax(120px, auto);
  gap: var(--space-3);
}

.ru-bento-card {
  border-radius: 14px;
  transition: transform 0.16s ease, border-color 0.16s ease;
}

.ru-bento-card:hover {
  transform: translateY(-2px);
}

.ru-bento-tall {
  grid-row: span 2;
  display: flex;
  flex-direction: column;
}

.ru-bento-wide {
  grid-column: span 2;
}

@media (max-width: 960px) {
  .ru-bento-monitoring {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .ru-bento-tall {
    grid-row: span 1;
  }
}

@media (max-width: 560px) {
  .ru-bento-monitoring {
    grid-template-columns: 1fr;
  }
  .ru-bento-wide {
    grid-column: span 1;
  }
}
</style>
