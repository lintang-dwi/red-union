<script setup lang="ts">
import { ref } from "vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const phpVersions = ["8.1", "8.2", "8.3", "8.4"];
const selectedVersion = ref("8.3");
const extensionName = ref("");
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

async function dispatchPhp(
  operation: string,
  parameters: Record<string, unknown>,
): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    errorMsg.value = "No target node selected.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fleet.dispatchJob({
      node_id: target.id,
      operation,
      parameters,
    });
    feedback.value = `Queued ${operation} (job ${res.job.id}) on ${target.hostname}.`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to queue PHP job.";
  }
}

function submitExtension(): void {
  const clean = extensionName.value.trim();
  if (!clean) {
    errorMsg.value = "Enter an extension name (for example: mbstring, curl, intl).";
    return;
  }
  void dispatchPhp("php.install_extension", {
    version: selectedVersion.value,
    extension: clean,
  });
}
</script>

<template>
  <section class="ru-page">
    <header>
      <h1 class="ru-page-title">PHP Runtimes</h1>
      <p class="ru-page-subtitle">
        Side-by-side PHP versions with isolated php-fpm systemd services and per-version extensions.
      </p>
    </header>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <div class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Version</th>
            <th>FPM Service</th>
            <th>Config Root</th>
            <th>Runtime Actions</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="ver in phpVersions" :key="ver">
            <td class="ru-mono">PHP {{ ver }}</td>
            <td class="ru-mono">php{{ ver }}-fpm</td>
            <td class="ru-mono">/etc/php/{{ ver }}/fpm</td>
            <td>
              <div class="ru-row-actions">
                <button
                  type="button"
                  class="ru-btn ru-btn--primary"
                  @click="dispatchPhp('php.install_version', { version: ver })"
                >
                  Install
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="dispatchPhp('php.manage_service', { version: ver, action: 'reload' })"
                >
                  Reload FPM
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="dispatchPhp('php.manage_service', { version: ver, action: 'restart' })"
                >
                  Restart FPM
                </button>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <form class="ru-surface ru-ext-form" @submit.prevent="submitExtension">
      <h2 class="ru-section-title">Install PHP Extension</h2>
      <div class="ru-ext-form__row">
        <select v-model="selectedVersion" class="ru-input" aria-label="PHP version">
          <option v-for="ver in phpVersions" :key="ver" :value="ver">PHP {{ ver }}</option>
        </select>
        <input
          v-model="extensionName"
          type="text"
          class="ru-input"
          placeholder="Extension slug (e.g. mbstring, gd, intl)"
        />
        <button type="submit" class="ru-btn ru-btn--dark">Install Extension</button>
      </div>
    </form>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-row-actions {
  display: flex;
  gap: var(--space-2);
  flex-wrap: wrap;
}

.ru-ext-form {
  padding: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.ru-ext-form__row {
  display: flex;
  gap: var(--space-3);
  flex-wrap: wrap;
}

.ru-input {
  min-height: 36px;
  padding: 0 var(--space-3);
  border: 1px solid var(--color-border-strong);
  border-radius: var(--radius-md);
  font-family: var(--font-sans);
  font-size: 14px;
}

.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
}
</style>
