<script setup lang="ts">
import { ref } from "vue";
import { useFleetStore } from "@/stores/fleet";
import type { PackageManifest } from "@/types/api";

const fleet = useFleetStore();
const actionFeedback = ref<string | null>(null);
const actionError = ref<string | null>(null);
const busyManifestId = ref<string | null>(null);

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
      {{ actionFeedback }}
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
                  type="button"
                  class="ru-btn ru-btn--primary"
                  :disabled="busyManifestId === m.package.id"
                  @click="runPackageAction(m, 'package.install')"
                >
                  Install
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
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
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
