<script setup lang="ts">
import { ref } from "vue";
import NodeCapabilitiesPanel from "./NodeCapabilitiesPanel.vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const issuedToken = ref<{ enrollment_token: string; expires_at: string } | null>(null);
const serverError = ref<string | null>(null);
const busy = ref(false);
const selectedNode = ref<{ id: string; hostname: string } | null>(null);

async function issueEnrollmentToken(): Promise<void> {
  if (!fleet.authToken) {
    serverError.value = "Sign in as Admin in Settings to issue an enrollment token.";
    return;
  }
  busy.value = true;
  serverError.value = null;
  try {
    issuedToken.value = await controlPlaneApi.createEnrollmentToken(fleet.authToken);
  } catch (err) {
    serverError.value =
      err instanceof Error ? err.message : "Failed to issue enrollment token.";
  } finally {
    busy.value = false;
  }
}

async function revokeAgent(nodeId: string): Promise<void> {
  if (!fleet.authToken) {
    serverError.value = "Sign in as Admin in Settings to revoke an Agent.";
    return;
  }
  serverError.value = null;
  try {
    await controlPlaneApi.revokeNode(fleet.authToken, nodeId);
    await fleet.refreshAll();
  } catch (err) {
    serverError.value = err instanceof Error ? err.message : "Failed to revoke Agent.";
  }
}
</script>

<template>
  <section class="ru-page">
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Servers</h1>
        <p class="ru-page-subtitle">
          Master local hosting node and enrolled remote Agent VPSs.
        </p>
      </div>
      <button
        type="button"
        class="ru-btn ru-btn--primary"
        :disabled="busy"
        @click="issueEnrollmentToken"
      >
        {{ busy ? "Generating..." : "Generate Agent Enrollment Token" }}
      </button>
    </header>

    <div v-if="serverError" class="ru-alert" role="alert">{{ serverError }}</div>

    <div v-if="issuedToken" class="ru-surface ru-token-box">
      <div class="ru-eyebrow">Single-Use Enrollment Token (Expires {{ issuedToken.expires_at }})</div>
      <div class="ru-mono ru-token-value">{{ issuedToken.enrollment_token }}</div>
      <p class="ru-token-hint">
        Configure RED_UNION_ENROLLMENT_TOKEN on the target Ubuntu Agent VPS and start the red-union-agent systemd service. Never run untrusted piped shell scripts.
      </p>
    </div>

    <div v-if="fleet.nodes.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No servers registered</p>
      <p class="ru-state-box__desc">
        Ensure the Red Union Control Plane is running to auto-register the Master local node.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Hostname</th>
            <th>Role</th>
            <th>OS</th>
            <th>Execution Path</th>
            <th>Status</th>
            <th>Action</th>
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
            <td class="ru-mono">{{ node.agent_version ?? "local_node" }}</td>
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
            <td>
              <button
                v-if="node.role === 'agent' && node.status !== 'offline'"
                type="button"
                class="ru-btn ru-btn--secondary"
                @click="revokeAgent(node.id)"
              >
                Revoke
              </button>
              <span v-else class="ru-mono ru-muted">N/A</span>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <NodeCapabilitiesPanel
      v-if="fleet.nodes.length > 0"
      :node-id="(selectedNode ?? fleet.nodes[0]).id"
      :hostname="(selectedNode ?? fleet.nodes[0]).hostname"
    />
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

.ru-token-box {
  padding: var(--space-4) var(--space-5);
  border-left: 3px solid var(--color-brand-primary);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.ru-token-value {
  padding: var(--space-2) var(--space-3);
  background: var(--color-chrome-bg);
  color: var(--color-chrome-text);
  border-radius: var(--radius-sm);
  word-break: break-all;
}

.ru-token-hint {
  margin: 0;
  font-size: 13px;
  color: var(--color-text-secondary);
}

.ru-muted {
  color: var(--color-text-muted);
}
</style>
