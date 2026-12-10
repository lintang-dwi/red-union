<script setup lang="ts">
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
</script>

<template>
  <section class="ru-page">
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Log</h1>
        <p class="ru-page-subtitle">
          Real-time operational logs executed on Master local_node or dispatched over RUAP to Agents.
        </p>
      </div>
      <span
        class="ru-badge"
        :class="fleet.sseConnected ? 'ru-badge--healthy' : 'ru-badge--warning'"
      >
        <span class="ru-badge__dot" aria-hidden="true" />
        {{ fleet.sseConnected ? "Live SSE Connected" : "SSE Reconnecting" }}
      </span>
    </header>

    <div v-if="fleet.filteredJobs.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No jobs in queue</p>
      <p class="ru-state-box__desc">
        Jobs follow queued -> dispatched -> running -> succeeded | failed | waiting_retry | cancelled.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Job ID</th>
            <th>Operation</th>
            <th>State</th>
            <th>Actor</th>
            <th>Created</th>
            <th>Error</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="job in fleet.filteredJobs" :key="job.id">
            <td class="ru-mono">{{ job.id }}</td>
            <td class="ru-mono">{{ job.operation }}</td>
            <td>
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
                  v-if="job.state === 'running' || job.state === 'queued' || job.state === 'dispatched'"
                  class="ru-spinner"
                  aria-hidden="true"
                />
                {{ job.state }}
              </span>
            </td>
            <td>{{ job.actor }}</td>
            <td class="ru-mono">{{ job.created_at }}</td>
            <td>{{ job.error_summary ?? "None" }}</td>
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

.ru-page__header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--space-4);
  flex-wrap: wrap;
}

.ru-spinner {
  display: inline-block;
  width: 10px;
  height: 10px;
  border: 2px solid currentColor;
  border-right-color: transparent;
  border-radius: 50%;
  animation: ru-spin 0.75s linear infinite;
}

@keyframes ru-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
