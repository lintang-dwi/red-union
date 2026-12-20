<script setup lang="ts">
import { ref, watch } from "vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";

interface NodeCapabilities {
  roles: string[];
  php_versions: string[];
  web_servers: string[];
  databases: string[];
}

const props = defineProps<{
  nodeId: string;
  hostname: string;
}>();

const fleet = useFleetStore();
const loading = ref(false);
const saving = ref(false);
const error = ref<string | null>(null);
const feedback = ref<string | null>(null);

const allRoles = ["web", "database", "mail", "backup"];
const roles = ref<string[]>(["web", "database"]);
const phpVersions = ref("8.3");
const webServers = ref("nginx");
const databases = ref("mariadb");

async function loadCapabilities(): Promise<void> {
  if (!fleet.authToken) return;
  loading.value = true;
  error.value = null;
  try {
    const data = await controlPlaneApi.getNodeCapabilities(fleet.authToken, props.nodeId);
    roles.value = data.capabilities.roles;
    phpVersions.value = data.capabilities.php_versions.join(", ");
    webServers.value = data.capabilities.web_servers.join(", ");
    databases.value = data.capabilities.databases.join(", ");
  } catch (err) {
    error.value = err instanceof Error ? err.message : "Failed to load capabilities.";
  } finally {
    loading.value = false;
  }
}

async function saveCapabilities(): Promise<void> {
  if (!fleet.authToken) {
    error.value = "Sign in as Admin/Operator in Settings to update capabilities.";
    return;
  }
  if (roles.value.length === 0) {
    error.value = "Select at least one service role.";
    return;
  }
  saving.value = true;
  error.value = null;
  feedback.value = null;
  try {
    const payload: NodeCapabilities = {
      roles: roles.value,
      php_versions: phpVersions.value.split(",").map((s) => s.trim()).filter(Boolean),
      web_servers: webServers.value.split(",").map((s) => s.trim()).filter(Boolean),
      databases: databases.value.split(",").map((s) => s.trim()).filter(Boolean),
    };
    await controlPlaneApi.updateNodeCapabilities(fleet.authToken, props.nodeId, payload);
    feedback.value = `Capabilities updated for ${props.hostname}.`;
  } catch (err) {
    error.value = err instanceof Error ? err.message : "Failed to update capabilities.";
  } finally {
    saving.value = false;
  }
}

watch(() => props.nodeId, loadCapabilities, { immediate: true });
</script>

<template>
  <section class="ru-surface ru-panel">
    <div class="ru-panel__header">
      <h2 class="ru-panel__title">
        <span class="ru-slash" aria-hidden="true">/</span>
        Service Capabilities — <span class="ru-mono">{{ hostname }}</span>
      </h2>
      <span v-if="loading" class="ru-meta">Loading...</span>
    </div>

    <div class="ru-panel__body">
      <div v-if="error" class="ru-alert" role="alert">{{ error }}</div>
      <div v-if="feedback" class="ru-feedback" role="status">{{ feedback }}</div>

      <form class="ru-cap-form" @submit.prevent="saveCapabilities">
        <div class="ru-field">
          <div class="ru-eyebrow">Service Roles</div>
          <div class="ru-row-actions">
            <label v-for="r in allRoles" :key="r" class="ru-checkbox-row">
              <input v-model="roles" type="checkbox" :value="r" />
              <span class="ru-mono">{{ r }}</span>
            </label>
          </div>
        </div>

        <div class="ru-cap-inputs">
          <label class="ru-field">
            <span class="ru-field__label">PHP Runtimes (comma-separated)</span>
            <input v-model="phpVersions" type="text" class="ru-input ru-mono" placeholder="8.2, 8.3" />
          </label>
          <label class="ru-field">
            <span class="ru-field__label">Web Servers</span>
            <input v-model="webServers" type="text" class="ru-input ru-mono" placeholder="nginx, apache2" />
          </label>
          <label class="ru-field">
            <span class="ru-field__label">Databases</span>
            <input v-model="databases" type="text" class="ru-input ru-mono" placeholder="mariadb, postgresql" />
          </label>
        </div>

        <div>
          <button type="submit" class="ru-btn ru-btn--primary" :disabled="saving || !fleet.authToken">
            {{ saving ? "Saving..." : "Save Node Capabilities" }}
          </button>
        </div>
      </form>
    </div>
  </section>
</template>

<style scoped>
.ru-cap-form {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-cap-inputs {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: var(--space-3);
}
</style>
