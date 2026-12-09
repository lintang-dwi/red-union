<script setup lang="ts">
import { RouterLink } from "vue-router";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
</script>

<template>
  <section class="ru-page">
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Dashboard</h1>
        <p class="ru-page-subtitle">
          Fleet inventory, Control Plane status, and operational jobs across Master and Agent nodes.
        </p>
      </div>
      <RouterLink to="/servers" class="ru-btn ru-btn--primary">
        Inspect Fleet
      </RouterLink>
    </header>

    <div class="ru-kpi-grid">
      <div class="ru-surface ru-kpi-card ru-kpi-card--accent">
        <div class="ru-eyebrow">Registered Nodes</div>
        <div class="ru-kpi-value">{{ fleet.nodes.length }}</div>
        <div class="ru-kpi-meta">{{ fleet.onlineNodesCount }} online</div>
      </div>

      <div class="ru-surface ru-kpi-card">
        <div class="ru-eyebrow">Control Plane</div>
        <div class="ru-kpi-value">
          {{ fleet.health?.status === "ok" ? "Online" : "Offline" }}
        </div>
        <div class="ru-kpi-meta ru-mono">
          {{ fleet.health ? `SQLite ${fleet.health.database}` : "API unreachable" }}
        </div>
      </div>

      <div class="ru-surface ru-kpi-card">
        <div class="ru-eyebrow">Active Jobs</div>
        <div class="ru-kpi-value">{{ fleet.activeJobsCount }}</div>
        <div class="ru-kpi-meta">{{ fleet.filteredJobs.length }} total recorded</div>
      </div>

      <div class="ru-surface ru-kpi-card">
        <div class="ru-eyebrow">Scope</div>
        <div class="ru-kpi-value">
          {{ fleet.selectedNode ? fleet.selectedNode.hostname : "All Nodes" }}
        </div>
        <div class="ru-kpi-meta">
          {{ fleet.selectedNode ? `Role: ${fleet.selectedNode.role}` : "Fleet-wide view" }}
        </div>
      </div>
    </div>

    <section class="ru-section">
      <div class="ru-section__header">
        <h2 class="ru-section-title">Server Overview</h2>
        <RouterLink to="/servers" class="ru-link">View all servers</RouterLink>
      </div>

      <div v-if="fleet.loading && fleet.nodes.length === 0" class="ru-state-box">
        <p class="ru-state-box__title">Loading registered nodes...</p>
        <p class="ru-state-box__desc">Querying Control Plane inventory at /api/v1/nodes.</p>
      </div>

      <div v-else-if="fleet.nodes.length === 0" class="ru-state-box">
        <p class="ru-state-box__title">No nodes available</p>
        <p class="ru-state-box__desc">
          Start the Rust Control Plane to register the Master local node and inspect fleet status.
        </p>
      </div>

      <div v-else class="ru-table-wrap">
        <table class="ru-table">
          <thead>
            <tr>
              <th>Hostname</th>
              <th>Role</th>
              <th>OS</th>
              <th>Status</th>
              <th>Execution Path</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="node in fleet.nodes" :key="node.id">
              <td class="ru-mono">{{ node.hostname }}</td>
              <td>
                <span
                  class="ru-badge"
                  :class="node.role === 'master' ? 'ru-badge--role-master' : 'ru-badge--role-agent'"
                >
                  {{ node.role.toUpperCase() }}
                </span>
              </td>
              <td>{{ node.os_name }} {{ node.os_version }}</td>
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
              <td class="ru-mono">
                {{ node.role === "master" ? "local_node (no agent daemon)" : "RUAP remote agent" }}
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>

    <section class="ru-section">
      <div class="ru-section__header">
        <h2 class="ru-section-title">Recent Jobs</h2>
        <RouterLink to="/jobs" class="ru-link">Open job queue</RouterLink>
      </div>

      <div v-if="fleet.filteredJobs.length === 0" class="ru-state-box">
        <p class="ru-state-box__title">No jobs recorded yet</p>
        <p class="ru-state-box__desc">
          Operational jobs (package installs, PHP-FPM reloads, Nginx config checks) will appear here once Phase 1 operations are dispatched.
        </p>
      </div>

      <div v-else class="ru-table-wrap">
        <table class="ru-table">
          <thead>
            <tr>
              <th>Operation</th>
              <th>State</th>
              <th>Actor</th>
              <th>Created</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="job in fleet.filteredJobs.slice(0, 10)" :key="job.id">
              <td class="ru-mono">{{ job.operation }}</td>
              <td>
                <span class="ru-badge">{{ job.state }}</span>
              </td>
              <td>{{ job.actor }}</td>
              <td class="ru-mono">{{ job.created_at }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-6);
}

.ru-page__header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--space-4);
  flex-wrap: wrap;
}

.ru-kpi-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--space-4);
}

.ru-kpi-card {
  padding: var(--space-4) var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.ru-kpi-card--accent {
  border-top: 3px solid var(--color-brand-primary);
}

.ru-kpi-meta {
  font-size: 12px;
  color: var(--color-text-secondary);
}

.ru-section {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.ru-section__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.ru-link {
  font-size: 13px;
  font-weight: 600;
  color: var(--color-brand-primary);
}

.ru-link:hover {
  text-decoration: underline;
}

@media (max-width: 1279px) {
  .ru-kpi-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 639px) {
  .ru-kpi-grid {
    grid-template-columns: 1fr;
  }
}
</style>
