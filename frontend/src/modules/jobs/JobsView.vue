<script setup lang="ts">
import { computed, ref } from "vue";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();

type StateFilter = "all" | "active" | "succeeded" | "failed" | "cancelled";

const stateFilter = ref<StateFilter>("all");

const filterTabs: Array<{ id: StateFilter; label: string }> = [
  { id: "all", label: "All" },
  { id: "active", label: "Active" },
  { id: "succeeded", label: "Succeeded" },
  { id: "failed", label: "Failed" },
  { id: "cancelled", label: "Cancelled" },
];

const activeStates = ["queued", "dispatched", "running", "waiting_retry"];

const visibleJobs = computed(() => {
  if (stateFilter.value === "all") return fleet.filteredJobs;
  if (stateFilter.value === "active") {
    return fleet.filteredJobs.filter((j) => activeStates.includes(j.state));
  }
  return fleet.filteredJobs.filter((j) => j.state === stateFilter.value);
});

function nodeHostname(nodeId: string): string {
  return fleet.nodes.find((n) => n.id === nodeId)?.hostname ?? nodeId;
}

function badgeClass(state: string): string {
  if (state === "succeeded") return "ru-badge--healthy";
  if (state === "failed") return "ru-badge--critical";
  if (state === "waiting_retry") return "ru-badge--warning";
  return "";
}
</script>

<template>
  <section class="ru-page">
    <RuPageHeader
      title="Jobs"
      subtitle="Typed operational jobs executed on the Master local node or dispatched over RUAP to Agents."
    >
      <div class="ru-chips">
        <span class="ru-chip">
          <span
            class="ru-chip__dot"
            :class="fleet.sseConnected ? '' : 'ru-chip__dot--warn'"
            aria-hidden="true"
          />
          {{ fleet.sseConnected ? "Live SSE connected" : "SSE reconnecting" }}
        </span>
      </div>
    </RuPageHeader>

    <div class="ru-seg" role="tablist" aria-label="Filter jobs by state">
      <button
        v-for="tab in filterTabs"
        :key="tab.id"
        type="button"
        role="tab"
        class="ru-seg__btn"
        :class="{ 'ru-seg__btn--active': stateFilter === tab.id }"
        :aria-selected="stateFilter === tab.id"
        @click="stateFilter = tab.id"
      >
        {{ tab.label }}
      </button>
    </div>

    <div v-if="visibleJobs.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No jobs in this view</p>
      <p class="ru-state-box__desc">
        Jobs follow queued &rarr; dispatched &rarr; running &rarr; succeeded | failed | waiting_retry | cancelled.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Job ID</th>
            <th>Operation</th>
            <th>State</th>
            <th>Node</th>
            <th>Actor</th>
            <th>Created</th>
            <th>Error</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="job in visibleJobs" :key="job.id">
            <td class="ru-mono ru-muted">{{ job.id.slice(0, 8) }}…</td>
            <td class="ru-mono"><strong>{{ job.operation }}</strong></td>
            <td>
              <span class="ru-badge" :class="badgeClass(job.state)">
                <span
                  v-if="activeStates.includes(job.state)"
                  class="ru-spinner"
                  aria-hidden="true"
                />
                {{ job.state }}
              </span>
            </td>
            <td class="ru-mono">{{ nodeHostname(job.node_id) }}</td>
            <td>{{ job.actor }}</td>
            <td class="ru-mono ru-muted">{{ job.created_at }}</td>
            <td class="ru-muted">{{ job.error_summary ?? "—" }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </section>
</template>
