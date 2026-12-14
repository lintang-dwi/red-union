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

const allRoles = ["web", "database", "dns", "mail", "backup"];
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
  <div class="ru-surface" style="margin-top: 16px; padding: 16px;">
    <div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 12px;">
      <strong>Service Capabilities — {{ hostname }}</strong>
      <span v-if="loading" class="ru-muted">Loading...</span>
    </div>

    <div v-if="error" class="ru-alert" role="alert">{{ error }}</div>
    <div v-if="feedback" class="ru-feedback" role="status">{{ feedback }}</div>

    <form @submit.prevent="saveCapabilities" style="display: grid; gap: 12px;">
      <div>
        <div class="ru-eyebrow">Service Roles</div>
        <div style="display: flex; gap: 12px; flex-wrap: wrap; margin-top: 6px;">
          <label v-for="r in allRoles" :key="r" style="display: flex; align-items: center; gap: 6px;">
            <input type="checkbox" :value="r" v-model="roles" />
            <span class="ru-mono">{{ r }}</span>
          </label>
        </div>
      </div>

      <div style="display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 12px;">
        <label>
          <span class="ru-eyebrow">PHP Runtimes (comma-separated)</span>
          <input v-model="phpVersions" type="text" class="ru-input" placeholder="8.2, 8.3" />
        </label>
        <label>
          <span class="ru-eyebrow">Web Servers</span>
          <input v-model="webServers" type="text" class="ru-input" placeholder="nginx, apache2" />
        </label>
        <label>
          <span class="ru-eyebrow">Databases</span>
          <input v-model="databases" type="text" class="ru-input" placeholder="mariadb, postgresql" />
        </label>
      </div>

      <div>
        <button type="submit" class="ru-btn ru-btn--primary" :disabled="saving || !fleet.authToken">
          {{ saving ? "Saving..." : "Save Node Capabilities" }}
        </button>
      </div>
    </form>
  </div>
</template>
