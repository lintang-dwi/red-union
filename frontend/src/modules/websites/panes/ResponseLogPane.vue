<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { RefreshCw, ShieldAlert } from "lucide-vue-next";
import { useSiteSettingsContext } from "../useSiteSettings";

const { site, fetchLogs } = useSiteSettingsContext();

type LogTab = "access" | "error" | "analysis";

const activeTab = ref<LogTab>("access");
const linesOption = ref<"50" | "100" | "500" | "all">("50");
const displayIpLocation = ref(false);
const logLines = ref<string[]>([]);
const logPath = ref("");
const logLoading = ref(false);
const logError = ref<string | null>(null);

const tabs: Array<{ id: LogTab; label: string }> = [
  { id: "access", label: "Access log" },
  { id: "error", label: "Error log" },
  { id: "analysis", label: "Log Security Analysis" },
];

const requestedLines = computed(() => (linesOption.value === "all" ? 2000 : Number(linesOption.value)));
const currentLogPath = computed(() => {
  const suffix = activeTab.value === "error" ? ".error.log" : ".log";
  return `/var/www/red-union/${site.value.site_slug}/logs/${site.value.domain}${suffix}`;
});

async function loadLogs(): Promise<void> {
  if (activeTab.value === "analysis") return;
  logLoading.value = true;
  logError.value = null;
  const result = await fetchLogs(activeTab.value, requestedLines.value);
  if (result.ok) {
    logLines.value = result.data.lines;
    logPath.value = result.data.path;
  } else {
    logLines.value = [];
    logError.value = result.message;
  }
  logLoading.value = false;
}

function selectTab(tab: LogTab): void {
  activeTab.value = tab;
  if (tab !== "analysis") void loadLogs();
}

watch(linesOption, () => {
  if (activeTab.value !== "analysis") void loadLogs();
});

onMounted(() => {
  void loadLogs();
});
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Response log</h3>

    <div class="ru-site-subtabs" role="tablist" aria-label="Log sections">
      <button
        v-for="tab in tabs"
        :key="tab.id"
        type="button"
        role="tab"
        class="ru-site-subtab"
        :class="{ 'ru-site-subtab--active': activeTab === tab.id }"
        :aria-selected="activeTab === tab.id"
        @click="selectTab(tab.id)"
      >
        {{ tab.label }}
      </button>
    </div>

    <template v-if="activeTab === 'analysis'">
      <div class="ru-state-box ru-site-statebox">
        <ShieldAlert :size="20" aria-hidden="true" />
        <p class="ru-state-box__title">Log Security Analysis is not available yet</p>
        <p class="ru-state-box__desc">
          Automated log threat analysis is not implemented in Red Union. Use the Access log and Error log
          tabs to inspect raw entries for this site.
        </p>
      </div>
    </template>

    <template v-else>
      <div class="ru-site-logbar">
        <button
          type="button"
          class="ru-btn ru-btn--secondary"
          :disabled="logLoading"
          @click="loadLogs"
        >
          <RefreshCw :size="14" aria-hidden="true" />
          {{ logLoading ? "Refreshing..." : "Refresh" }}
        </button>
        <label class="ru-site-check">
          <input v-model="displayIpLocation" type="checkbox" />
          <span>Display IP Location</span>
        </label>
        <span class="ru-site-logbar__spacer" />
        <label class="ru-site-label ru-site-label--inline" for="log-lines">Lines</label>
        <select id="log-lines" v-model="linesOption" class="ru-select ru-site-select-sm" :disabled="logLoading">
          <option value="50">Last 50</option>
          <option value="100">Last 100</option>
          <option value="500">Last 500</option>
          <option value="all">All (latest 2000)</option>
        </select>
      </div>

      <p v-if="displayIpLocation" class="ru-site-hint" role="status">
        IP geolocation lookup is not available in Red Union yet; raw log lines are shown without location
        annotations.
      </p>

      <div v-if="logError" class="ru-alert" role="alert">{{ logError }}</div>

      <div class="ru-site-logviewer" role="log" aria-label="Site log viewer" tabindex="0">
        <div v-if="logLoading" class="ru-site-logviewer__empty">
          <span class="ru-spinner" aria-hidden="true" /> Loading log lines...
        </div>
        <div v-else-if="logLines.length === 0" class="ru-site-logviewer__empty">
          No log entries available.
        </div>
        <pre v-else class="ru-site-logviewer__pre">{{ logLines.join("\n") }}</pre>
      </div>

      <div class="ru-site-logfooter">
        <span class="ru-mono">From {{ logPath || currentLogPath }}</span>
        <span class="ru-site-hint ru-site-hint--inline">
          The backend returns at most the latest 2000 lines. If the site is behind a CDN, the logged IP
          may be the CDN edge address.
        </span>
      </div>
    </template>
  </div>
</template>
