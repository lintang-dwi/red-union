<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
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
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Software Center</h1>
        <p class="ru-page-subtitle">
          Declarative TOML manifests from verified external APT repositories. Target node:
          <strong class="ru-mono">
            {{ fleet.targetNodeForAction ? fleet.targetNodeForAction.hostname : "None" }}
          </strong>
        </p>
      </div>
    </header>

    <div v-if="actionFeedback" class="ru-surface ru-feedback" role="status">
      <span v-if="isLiveJobRunning" class="ru-spinner" aria-hidden="true" />
      <span>
        {{ actionFeedback }}
        <template v-if="activeJob"> — Status: <strong>{{ activeJob.state }}</strong></template>
      </span>
    </div>
    <div v-if="actionError" class="ru-alert" role="alert">
      {{ actionError }}
    </div>

    <div v-if="fleet.manifests.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No software manifests loaded</p>
      <p class="ru-state-box__desc">
        Ensure the Control Plane is running and manifests/ contains declarative TOML definitions.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Package</th>
            <th>Category</th>
            <th>Source & Publisher</th>
            <th>Trust Tier</th>
            <th>Ubuntu Support</th>
            <th>Packages</th>
            <th>Action</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="m in fleet.manifests" :key="m.package.id">
            <td>
              <div class="ru-pkg-name">{{ m.package.name }}</div>
              <div class="ru-mono ru-pkg-id">{{ m.package.id }} ({{ m.package.version }})</div>
            </td>
            <td class="ru-mono">{{ m.package.category }}</td>
            <td>
              <div>{{ m.source.publisher }}</div>
              <div class="ru-mono ru-pkg-id">{{ m.source.repository_url }}</div>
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
                  class="ru-btn ru-btn--primary"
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
                  Host Installed
                </span>
                <button
                  v-if="installedManifestIds.includes(m.package.id)"
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="m.package.category === 'php' ? (managePhpVersion = m.package.version) : (manageGenericManifest = m)"
                >
                  Manage
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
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

    <div
      v-if="showMessageBox && activeManifest"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Messages Box"
      @click.self="showMessageBox = false"
    >
      <div class="ru-surface ru-modal">
        <header class="ru-modal__header">
          <strong>Messages Box</strong>
          <button type="button" class="ru-btn ru-btn--secondary" @click="showMessageBox = false">
            Close
          </button>
        </header>
        <div class="ru-modal__body">
          <div class="ru-msg-row">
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
          <div class="ru-mono ru-msg-meta">Job ID: {{ activeJobId }}</div>
          <div class="ru-msg-packages">
            <div class="ru-eyebrow">Packages</div>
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
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.72);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--space-4);
  z-index: 50;
}

.ru-modal {
  width: 100%;
  max-width: 520px;
  border-top: 3px solid var(--color-brand-primary);
}

.ru-modal__header {
  padding: var(--space-3) var(--space-4);
  border-bottom: 1px solid var(--color-border);
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.ru-modal__body {
  padding: var(--space-4);
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.ru-msg-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
}

.ru-msg-meta {
  font-size: var(--text-xs);
  color: var(--color-text-muted);
}

.ru-pkg-list {
  margin: var(--space-2) 0 0;
  padding-left: var(--space-4);
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: var(--text-xs);
}

.ru-pkg-name {
  font-weight: 600;
}

.ru-pkg-id {
  font-size: 12px;
  color: var(--color-text-muted);
}

.ru-row-actions {
  display: flex;
  gap: var(--space-2);
}

.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
  font-size: 14px;
}
</style>
