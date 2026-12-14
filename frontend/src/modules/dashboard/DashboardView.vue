<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { RouterLink } from "vue-router";
import { Activity, Database, Globe, Server } from "lucide-vue-next";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { NodeMetricSnapshot } from "@/types/api";

const fleet = useFleetStore();
const selectedRange = ref<"1h" | "6h" | "24h" | "7d">("1h");
const masterSnapshot = ref<NodeMetricSnapshot | null>(null);
let metricsAbort: AbortController | null = null;

async function fetchMasterMetrics(): Promise<void> {
  if (!fleet.authToken) {
    masterSnapshot.value = null;
    return;
  }
  metricsAbort?.abort();
  metricsAbort = new AbortController();
  try {
    const body = await controlPlaneApi.getMonitoring(fleet.authToken, metricsAbort.signal);
    masterSnapshot.value = body.snapshots[0] ?? null;
  } catch (err) {
    if (err instanceof DOMException && err.name === "AbortError") return;
  }
}

const cpuPct = computed(() => Math.round(masterSnapshot.value?.cpu_usage_pct ?? 0));
const memPct = computed(() => {
  const s = masterSnapshot.value;
  if (!s || s.memory_total_mb <= 0) return 0;
  return Math.round((s.memory_used_mb / s.memory_total_mb) * 100);
});
const diskPct = computed(() => {
  const s = masterSnapshot.value;
  if (!s || s.disk_total_gb <= 0) return 0;
  return Math.round((s.disk_used_gb / s.disk_total_gb) * 100);
});

onMounted(() => {
  void fetchMasterMetrics();
});

watch(() => fleet.authToken, () => {
  void fetchMasterMetrics();
});

onBeforeUnmount(() => {
  metricsAbort?.abort();
});
</script>

<template>
  <section class="ru-page">
    <header class="ru-hero">
      <h1 class="ru-hero__title">
        Welcome to <span class="ru-hero__brand">Red Union</span>
      </h1>
      <p class="ru-hero__subtitle">
        Manage your servers, websites, runtimes, and operational jobs in one place.
      </p>
    </header>

    <div class="ru-kpi-grid">
      <div class="ru-surface ru-kpi-card">
        <div class="ru-kpi-icon">
          <Server :size="20" aria-hidden="true" />
        </div>
        <div class="ru-kpi-body">
          <div class="ru-kpi-value">{{ fleet.nodes.length }}</div>
          <div class="ru-kpi-label">Total Servers · {{ fleet.onlineNodesCount }} online</div>
        </div>
      </div>

      <div class="ru-surface ru-kpi-card">
        <div class="ru-kpi-icon">
          <Globe :size="20" aria-hidden="true" />
        </div>
        <div class="ru-kpi-body">
          <div class="ru-kpi-value">{{ fleet.websites.length }}</div>
          <div class="ru-kpi-label">Websites</div>
        </div>
      </div>

      <div class="ru-surface ru-kpi-card">
        <div class="ru-kpi-icon">
          <Database :size="20" aria-hidden="true" />
        </div>
        <div class="ru-kpi-body">
          <div class="ru-kpi-value">{{ fleet.manifests.length }}</div>
          <div class="ru-kpi-label">Software Manifests</div>
        </div>
      </div>

      <div class="ru-surface ru-kpi-card">
        <div class="ru-kpi-icon">
          <Activity :size="20" aria-hidden="true" />
        </div>
        <div class="ru-kpi-body">
          <div class="ru-kpi-value">{{ fleet.activeJobsCount }}</div>
          <div class="ru-kpi-label">Active Jobs</div>
        </div>
      </div>
    </div>

    <div class="ru-main-grid">
      <div class="ru-col">
        <section class="ru-surface ru-panel">
          <div class="ru-panel__header">
            <h2 class="ru-panel__title">
              <span class="ru-slash" aria-hidden="true">/</span> Servers
            </h2>
            <RouterLink to="/servers" class="ru-link">View all →</RouterLink>
          </div>

          <div v-if="fleet.nodes.length === 0" class="ru-empty-inline">
            No servers registered. Start the Control Plane to register Master.
          </div>

          <div v-else class="ru-list">
            <div v-for="node in fleet.nodes.slice(0, 4)" :key="node.id" class="ru-list__row">
              <div class="ru-node-info">
                <span
                  class="ru-dot"
                  :class="node.status === 'online' ? 'ru-dot--ok' : 'ru-dot--down'"
                  aria-hidden="true"
                />
                <div>
                  <div class="ru-mono"><strong>{{ node.hostname }}</strong></div>
                  <div class="ru-meta">{{ node.os_name }} {{ node.os_version }} · {{ node.role }}</div>
                </div>
              </div>
              <span
                class="ru-badge"
                :class="node.status === 'online' ? 'ru-badge--healthy' : 'ru-badge--critical'"
              >
                {{ node.status }}
              </span>
            </div>
          </div>
        </section>

        <section class="ru-surface ru-panel">
          <div class="ru-panel__header">
            <h2 class="ru-panel__title">
              <span class="ru-slash" aria-hidden="true">/</span> Recent Activity
            </h2>
            <RouterLink to="/jobs" class="ru-link">View all →</RouterLink>
          </div>

          <div v-if="fleet.filteredJobs.length === 0" class="ru-empty-inline">
            No operational jobs recorded yet.
          </div>

          <div v-else class="ru-list">
            <div v-for="job in fleet.filteredJobs.slice(0, 4)" :key="job.id" class="ru-list__row">
              <div>
                <div class="ru-mono">{{ job.operation }}</div>
                <div class="ru-meta">{{ job.actor }} · {{ job.created_at }}</div>
              </div>
              <span
                class="ru-badge"
                :class="
                  job.state === 'succeeded'
                    ? 'ru-badge--healthy'
                    : job.state === 'failed'
                      ? 'ru-badge--critical'
                      : ''
                "
              >
                {{ job.state }}
              </span>
            </div>
          </div>
        </section>
      </div>

      <div class="ru-col">
        <section class="ru-surface ru-panel">
          <div class="ru-panel__header">
            <h2 class="ru-panel__title">
              <span class="ru-slash" aria-hidden="true">/</span> System Overview
            </h2>
            <div class="ru-tabs" role="tablist" aria-label="Timeframe">
              <button
                v-for="r in (['1h', '6h', '24h', '7d'] as const)"
                :key="r"
                type="button"
                class="ru-tab"
                :class="{ 'ru-tab--active': selectedRange === r }"
                @click="selectedRange = r"
              >
                {{ r }}
              </button>
            </div>
          </div>

          <div class="ru-bars">
            <div class="ru-bar-row">
              <div class="ru-bar-label">
                <span class="ru-meta">CPU</span>
                <span class="ru-mono">{{ cpuPct }}%</span>
              </div>
              <div class="ru-bar-track">
                <div class="ru-bar-fill ru-bar-fill--red" :style="{ width: `${cpuPct}%` }" />
              </div>
            </div>

            <div class="ru-bar-row">
              <div class="ru-bar-label">
                <span class="ru-meta">Memory</span>
                <span class="ru-mono">{{ memPct }}%</span>
              </div>
              <div class="ru-bar-track">
                <div class="ru-bar-fill ru-bar-fill--red" :style="{ width: `${memPct}%` }" />
              </div>
            </div>

            <div class="ru-bar-row">
              <div class="ru-bar-label">
                <span class="ru-meta">Disk</span>
                <span class="ru-mono">{{ diskPct }}%</span>
              </div>
              <div class="ru-bar-track">
                <div class="ru-bar-fill ru-bar-fill--neutral" :style="{ width: `${diskPct}%` }" />
              </div>
            </div>
          </div>

          <div class="ru-panel__footer">
            <RouterLink to="/monitoring" class="ru-btn ru-btn--primary">
              Open Monitoring
            </RouterLink>
          </div>
        </section>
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

.ru-hero__title {
  margin: 0;
  font-size: 28px;
  line-height: 36px;
  font-weight: 700;
  color: var(--color-text-primary);
}

.ru-hero__brand {
  color: var(--color-brand-primary);
}

.ru-hero__subtitle {
  margin: var(--space-1) 0 0;
  font-size: 14px;
  color: var(--color-text-muted);
}

.ru-kpi-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--space-4);
}

.ru-kpi-card {
  padding: var(--space-4);
  border-left: 3px solid var(--color-brand-primary);
  display: flex;
  align-items: center;
  gap: var(--space-4);
}

.ru-kpi-icon {
  width: 40px;
  height: 40px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--color-brand-subtle);
  border: 1px solid var(--color-brand-border);
  color: var(--color-brand-primary);
  border-radius: var(--radius-sm);
  flex-shrink: 0;
}

.ru-kpi-body {
  display: flex;
  flex-direction: column;
}

.ru-kpi-label,
.ru-meta {
  font-size: 12px;
  color: var(--color-text-muted);
}

.ru-main-grid {
  display: grid;
  grid-template-columns: 1.35fr 1fr;
  gap: var(--space-4);
  align-items: start;
}

.ru-col {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-panel {
  padding: var(--space-4) var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.ru-panel__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-bottom: var(--space-2);
  border-bottom: 1px solid var(--color-border);
}

.ru-panel__title {
  margin: 0;
  font-size: 15px;
  font-weight: 600;
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.ru-slash {
  color: var(--color-brand-primary);
  font-weight: 700;
}

.ru-tabs {
  display: flex;
  gap: 4px;
}

.ru-tab {
  padding: 2px 8px;
  font-size: 12px;
  font-family: var(--font-mono);
  background: transparent;
  border: 1px solid var(--color-border);
  border-radius: var(--radius-sm);
  color: var(--color-text-muted);
  cursor: pointer;
}

.ru-tab--active {
  background: var(--color-brand-primary);
  border-color: var(--color-brand-primary);
  color: #ffffff;
}

.ru-bars {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  padding: var(--space-2) 0;
}

.ru-bar-row {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ru-bar-label {
  display: flex;
  justify-content: space-between;
  font-size: 12px;
}

.ru-bar-track {
  height: 6px;
  background: var(--color-surface-subtle);
  border: 1px solid var(--color-border);
  border-radius: var(--radius-sm);
  overflow: hidden;
}

.ru-bar-fill {
  height: 100%;
  transition: width 0.2s ease;
}

.ru-bar-fill--red {
  background: var(--color-brand-primary);
}

.ru-bar-fill--neutral {
  background: var(--color-text-muted);
}

.ru-list {
  display: flex;
  flex-direction: column;
}

.ru-list__row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  padding: var(--space-2) 0;
  border-bottom: 1px solid var(--color-border);
}

.ru-list__row:last-child {
  border-bottom: none;
}

.ru-node-info {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.ru-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex-shrink: 0;
}

.ru-dot--ok {
  background: #22c55e;
}

.ru-dot--down {
  background: var(--color-brand-primary);
}

.ru-panel__footer {
  padding-top: var(--space-2);
}

.ru-empty-inline {
  padding: var(--space-4) 0;
  color: var(--color-text-muted);
  font-size: 13px;
}

.ru-link {
  font-size: 13px;
  font-weight: 600;
  color: var(--color-text-secondary);
}

.ru-link:hover {
  color: var(--color-brand-primary);
}

@media (max-width: 1100px) {
  .ru-kpi-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .ru-main-grid {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 639px) {
  .ru-kpi-grid {
    grid-template-columns: 1fr;
  }
}
</style>
