<script setup lang="ts">
import { computed, ref } from "vue";
import { Cpu, Network, Server, ShieldCheck } from "lucide-vue-next";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
import NodeCapabilitiesPanel from "./NodeCapabilitiesPanel.vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const issuedToken = ref<{ enrollment_token: string; expires_at: string } | null>(null);
const serverError = ref<string | null>(null);
const busy = ref(false);
const selectedNode = ref<{ id: string; hostname: string } | null>(null);

const masterCount = computed(() => fleet.nodes.filter((n) => n.role === "master").length);
const agentCount = computed(() => fleet.nodes.filter((n) => n.role === "agent").length);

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
    <RuPageHeader
      title="Servers"
      subtitle="Master local hosting node and enrolled remote Agent VPSs."
    >
      <button
        type="button"
        class="ru-btn ru-btn--primary"
        :disabled="busy"
        @click="issueEnrollmentToken"
      >
        {{ busy ? "Generating..." : "Generate Agent Enrollment Token" }}
      </button>
    </RuPageHeader>

    <div class="ru-bento-4">
      <div class="ru-tile ru-tile--hero">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Total Nodes</span>
          <span class="ru-tile__icon" aria-hidden="true"><Server :size="16" /></span>
        </div>
        <div class="ru-tile__value">{{ fleet.nodes.length }}</div>
        <div class="ru-tile__sub">{{ fleet.onlineNodesCount }} online now</div>
      </div>

      <div class="ru-tile ru-tile--accent">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Master Local</span>
          <span class="ru-tile__icon" aria-hidden="true"><ShieldCheck :size="16" /></span>
        </div>
        <div class="ru-tile__value">{{ masterCount }}</div>
        <div class="ru-tile__sub">Direct local_node execution</div>
      </div>

      <div class="ru-tile">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Remote Agents</span>
          <span class="ru-tile__icon" aria-hidden="true"><Network :size="16" /></span>
        </div>
        <div class="ru-tile__value">{{ agentCount }}</div>
        <div class="ru-tile__sub">Signed RUAP over HTTPS</div>
      </div>

      <div class="ru-tile">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Online Health</span>
          <span class="ru-tile__icon" aria-hidden="true"><Cpu :size="16" /></span>
        </div>
        <div class="ru-tile__value">
          {{ fleet.nodes.length > 0 ? Math.round((fleet.onlineNodesCount / fleet.nodes.length) * 100) : 0 }}%
        </div>
        <div class="ru-tile__sub">Fleet availability</div>
      </div>
    </div>

    <div v-if="serverError" class="ru-alert" role="alert">{{ serverError }}</div>

    <div v-if="issuedToken" class="ru-surface ru-token-box">
      <div class="ru-eyebrow">Single-Use Enrollment Token (Expires {{ issuedToken.expires_at }})</div>
      <div class="ru-code">{{ issuedToken.enrollment_token }}</div>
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
            <td class="ru-mono"><strong>{{ node.hostname }}</strong></td>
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
                class="ru-btn ru-btn--secondary ru-btn--sm"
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
.ru-token-box {
  padding: var(--space-4) var(--space-5);
  border-left: 3px solid var(--color-brand-primary);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
}

.ru-token-hint {
  margin: 0;
  font-size: 13px;
  color: var(--color-text-secondary);
}
</style>
