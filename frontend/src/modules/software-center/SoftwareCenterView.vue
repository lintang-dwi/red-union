<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { CheckCircle2, Layers, Package, Server } from "lucide-vue-next";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { PackageManifest } from "@/types/api";
import PhpManageModal from "./PhpManageModal.vue";
import ServiceManageModal from "./ServiceManageModal.vue";

const fleet = useFleetStore();
const actionFeedback = ref<string | null>(null);
const actionError = ref<string | null>(null);
const installedManifestIds = ref<string[]>([]);
const systemInstalledManifestIds = ref<string[]>([]);
const activeCategory = ref<string>("all");

let softwareAbort: AbortController | null = null;

async function loadInstalledSoftware(): Promise<void> {
  if (!fleet.authToken) {
    installedManifestIds.value = [];
    systemInstalledManifestIds.value = [];
    return;
  }
  softwareAbort?.abort();
  softwareAbort = new AbortController();
  try {
    const data = await controlPlaneApi.getInstalledSoftware(
      fleet.authToken,
      fleet.targetNodeForAction?.id,
      softwareAbort.signal,
    );
    installedManifestIds.value = data.installed_manifests;
    systemInstalledManifestIds.value = data.system_installed_manifests;
  } catch (err) {
    if (err instanceof DOMException && err.name === "AbortError") return;
    actionError.value =
      err instanceof Error ? err.message : "Failed to load installed software.";
  }
}

watch(
  [() => fleet.authToken, () => fleet.selectedNodeId],
  () => {
    void loadInstalledSoftware();
  },
);

onMounted(() => {
  void loadInstalledSoftware();
});

onBeforeUnmount(() => {
  softwareAbort?.abort();
});

const categories = computed(() => {
  const set = new Set<string>();
  for (const m of fleet.manifests) {
    set.add(m.package.category);
  }
  return ["all", ...Array.from(set)];
});

const visibleManifests = computed(() => {
  if (activeCategory.value === "all") return fleet.manifests;
  return fleet.manifests.filter((m) => m.package.category === activeCategory.value);
});

const busyManifestId = ref<string | null>(null);
const activeJobId = ref<string | null>(null);
const activeManifest = ref<PackageManifest | null>(null);
const showMessageBox = ref(false);
const managePhpVersion = ref<string | null>(null);
const manageGenericManifest = ref<PackageManifest | null>(null);
const activeJob = computed(() =>
  activeJobId.value ? fleet.jobs.find((j) => j.id === activeJobId.value) ?? null : null,
);
const isLiveJobRunning = computed(
  () =>
    activeJob.value !== null &&
    (activeJob.value.state === "queued" ||
      activeJob.value.state === "dispatched" ||
      activeJob.value.state === "running"),
);

watch(
  () => activeJob.value?.state,
  (state) => {
    if (state === "succeeded") {
      void loadInstalledSoftware();
    }
  },
);

async function runPackageAction(
  manifest: PackageManifest,
  operation: "package.install" | "package.remove",
): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    actionError.value = "No target node available.";
    return;
  }

  busyManifestId.value = manifest.package.id;
  actionFeedback.value = null;
  actionError.value = null;

  try {
    const res = await fleet.dispatchJob({
      node_id: target.id,
      operation,
      parameters: { manifest_id: manifest.package.id },
    });
    activeJobId.value = res.job.id;
    activeManifest.value = manifest;
    showMessageBox.value = true;
    actionFeedback.value = `Job ${res.job.id} queued (${res.execution_target}) for ${manifest.package.name} on ${target.hostname}.`;
  } catch (err) {
    actionError.value = err instanceof Error ? err.message : "Failed to dispatch package job.";
  } finally {
    busyManifestId.value = null;
  }
}
</script>

<template>
  <section class="ru-page">
    <RuPageHeader
      title="Software Center"
      subtitle="Declarative TOML manifests from verified APT repositories."
    >
      <div class="ru-chips">
        <span class="ru-chip">
          <span class="ru-chip__dot ru-chip__dot--brand" aria-hidden="true" />
          Target: <strong class="ru-mono">{{ fleet.targetNodeForAction ? fleet.targetNodeForAction.hostname : "None" }}</strong>
        </span>
      </div>
    </RuPageHeader>

    <div class="ru-bento-4">
      <div class="ru-tile ru-tile--hero">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Installed</span>
          <span class="ru-tile__icon" aria-hidden="true"><CheckCircle2 :size="16" /></span>
        </div>
        <div class="ru-tile__value">{{ installedManifestIds.length }}</div>
        <div class="ru-tile__sub">Managed packages active</div>
      </div>

      <div class="ru-tile ru-tile--accent">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Catalog Manifests</span>
          <span class="ru-tile__icon" aria-hidden="true"><Package :size="16" /></span>
        </div>
        <div class="ru-tile__value">{{ fleet.manifests.length }}</div>
        <div class="ru-tile__sub">Verified TOML definitions</div>
      </div>

      <div class="ru-tile">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Host Detected</span>
          <span class="ru-tile__icon" aria-hidden="true"><Layers :size="16" /></span>
        </div>
        <div class="ru-tile__value">{{ systemInstalledManifestIds.length }}</div>
        <div class="ru-tile__sub">Pre-existing on host OS</div>
      </div>

      <div class="ru-tile">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Target Node</span>
          <span class="ru-tile__icon" aria-hidden="true"><Server :size="16" /></span>
        </div>
        <div class="ru-tile__value ru-tile__value--sm ru-mono">
          {{ fleet.targetNodeForAction?.hostname ?? "None" }}
        </div>
        <div class="ru-tile__sub">{{ fleet.targetNodeForAction?.role.toUpperCase() ?? "—" }}</div>
      </div>
    </div>

    <div v-if="actionFeedback" class="ru-feedback" role="status">
      <span v-if="isLiveJobRunning" class="ru-spinner" aria-hidden="true" />
      <span>
        {{ actionFeedback }}
        <template v-if="activeJob"> — Status: <strong>{{ activeJob.state }}</strong></template>
      </span>
    </div>
    <div v-if="actionError" class="ru-alert" role="alert">
      {{ actionError }}
    </div>

    <section class="ru-surface ru-panel">
      <div class="ru-panel__header">
        <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Available software</h2>
        <div v-if="categories.length > 1" class="ru-seg" role="tablist" aria-label="Software categories">
          <button
            v-for="cat in categories"
            :key="cat"
            type="button"
            role="tab"
            class="ru-seg__btn"
            :class="{ 'ru-seg__btn--active': activeCategory === cat }"
            :aria-selected="activeCategory === cat"
            @click="activeCategory = cat"
          >
            {{ cat === "all" ? "All" : cat.toUpperCase() }}
          </button>
        </div>
      </div>

      <div v-if="visibleManifests.length === 0" class="ru-state-box ru-state-box--flush">
        <p class="ru-state-box__title">No software manifests loaded</p>
        <p class="ru-state-box__desc">
          Ensure the Control Plane is running and <span class="ru-mono">manifests/</span> contains declarative TOML definitions.
        </p>
      </div>

      <div v-else class="ru-table-wrap ru-table-wrap--flush">
        <table class="ru-table">
          <thead>
            <tr>
              <th>Package</th>
              <th>Category</th>
              <th>Source &amp; publisher</th>
              <th>Trust tier</th>
              <th>Ubuntu support</th>
              <th>Packages</th>
              <th>Action</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="m in visibleManifests" :key="m.package.id">
              <td>
                <div class="ru-pkg-name">{{ m.package.name }}</div>
                <div class="ru-mono ru-muted">{{ m.package.id }} ({{ m.package.version }})</div>
              </td>
              <td class="ru-mono">{{ m.package.category }}</td>
              <td>
                <div>{{ m.source.publisher }}</div>
                <div class="ru-mono ru-muted">{{ m.source.repository_url }}</div>
              </td>
              <td>
                <span
                  class="ru-badge"
                  :class="
                    m.source.trust_tier === 'official'
                      ? 'ru-badge--healthy'
                      : m.source.trust_tier === 'vendor'
                        ? 'ru-badge--role-agent'
                        : 'ru-badge--warning'
                  "
                >
                  {{ m.source.trust_tier }}
                </span>
              </td>
              <td class="ru-mono">{{ m.source.supported_ubuntu.join(", ") }}</td>
              <td class="ru-mono">{{ m.install.packages.join(", ") }}</td>
              <td>
                <div class="ru-row-actions">
                  <button
                    v-if="!installedManifestIds.includes(m.package.id)"
                    type="button"
                    class="ru-btn ru-btn--primary ru-btn--sm"
                    :disabled="busyManifestId === m.package.id"
                    @click="runPackageAction(m, 'package.install')"
                  >
                    Install
                  </button>
                  <span
                    v-if="systemInstalledManifestIds.includes(m.package.id)"
                    class="ru-badge ru-badge--warning"
                    title="Already installed on host outside Red Union"
                  >
                    Host installed
                  </span>
                  <button
                    v-if="installedManifestIds.includes(m.package.id)"
                    type="button"
                    class="ru-btn ru-btn--secondary ru-btn--sm"
                    @click="m.package.category === 'php' ? (managePhpVersion = m.package.version) : (manageGenericManifest = m)"
                  >
                    Manage
                  </button>
                  <button
                    type="button"
                    class="ru-btn ru-btn--secondary ru-btn--sm"
                    :disabled="busyManifestId === m.package.id"
                    @click="runPackageAction(m, 'package.remove')"
                  >
                    Remove
                  </button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>

    <div
      v-if="showMessageBox && activeManifest"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Package job status"
      @click.self="showMessageBox = false"
    >
      <div class="ru-surface ru-modal">
        <header class="ru-modal__header">
          <h2 class="ru-modal__title">Package job</h2>
          <button type="button" class="ru-btn ru-btn--secondary ru-btn--sm" @click="showMessageBox = false">
            Close
          </button>
        </header>
        <div class="ru-modal__body">
          <div class="ru-row-actions ru-modal-toprow">
            <strong>{{ activeManifest.package.name }} ({{ activeManifest.package.version }})</strong>
            <span
              class="ru-badge"
              :class="
                activeJob?.state === 'succeeded'
                  ? 'ru-badge--healthy'
                  : activeJob?.state === 'failed'
                    ? 'ru-badge--critical'
                    : ''
              "
            >
              <span v-if="isLiveJobRunning" class="ru-spinner" aria-hidden="true" />
              {{ activeJob?.state ?? "queued" }}
            </span>
          </div>
          <div class="ru-mono ru-muted">Job ID: {{ activeJobId }}</div>
          <div>
            <div class="ru-eyebrow ru-pkg-heading">Packages</div>
            <ul class="ru-pkg-list">
              <li v-for="pkg in activeManifest.install.packages" :key="pkg" class="ru-mono">
                {{ pkg }}
              </li>
            </ul>
          </div>
          <div v-if="activeJob?.error_summary" class="ru-alert">
            {{ activeJob.error_summary }}
          </div>
        </div>
      </div>
    </div>

    <PhpManageModal
      v-if="managePhpVersion"
      :version="managePhpVersion"
      @close="managePhpVersion = null"
    />

    <ServiceManageModal
      v-if="manageGenericManifest"
      :manifest="manageGenericManifest"
      @close="manageGenericManifest = null"
      @action="(op) => { if (manageGenericManifest) { const m = manageGenericManifest; manageGenericManifest = null; void runPackageAction(m, op); } }"
    />
  </section>
</template>

<style scoped>
.ru-pkg-name {
  font-weight: 600;
}

.ru-modal-toprow {
  justify-content: space-between;
  width: 100%;
}

.ru-pkg-heading {
  margin-bottom: var(--space-2);
}

.ru-pkg-list {
  margin: 0;
  padding-left: var(--space-4);
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 13px;
}
</style>
