<script setup lang="ts">
import { ref } from "vue";
import { HardDrive, ShieldCheck } from "lucide-vue-next";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const fwPort = ref(443);
const fwProtocol = ref<"tcp" | "udp">("tcp");
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

async function dispatchInfra(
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
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch operation.";
  }
}
</script>

<template>
  <section class="ru-page">
    <RuPageHeader
      title="Security"
      subtitle="Host firewall rules (UFW), storage inspection, and container runtime checks."
    >
      <div class="ru-chips">
        <span class="ru-chip">
          <ShieldCheck :size="14" aria-hidden="true" />
          Node: <strong class="ru-mono">{{ fleet.targetNodeForAction ? fleet.targetNodeForAction.hostname : "no node" }}</strong>
        </span>
      </div>
    </RuPageHeader>

    <div v-if="feedback" class="ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <div class="ru-grid">
      <div class="ru-surface ru-panel">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Firewall (UFW)</h2>
        </div>
        <div class="ru-panel__body">
          <div class="ru-form-grid">
            <div class="ru-field">
              <label class="ru-field__label" for="sec-fw-port">Port</label>
              <input id="sec-fw-port" v-model.number="fwPort" type="number" min="1" max="65535" class="ru-input ru-mono" />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="sec-fw-proto">Protocol</label>
              <select id="sec-fw-proto" v-model="fwProtocol" class="ru-select">
                <option value="tcp">TCP</option>
                <option value="udp">UDP</option>
              </select>
            </div>
          </div>
          <div class="ru-row-actions">
            <button
              type="button"
              class="ru-btn ru-btn--primary"
              @click="dispatchInfra('firewall.allow_port', { port: fwPort, protocol: fwProtocol })"
            >
              Allow port
            </button>
            <button
              type="button"
              class="ru-btn ru-btn--secondary"
              @click="dispatchInfra('firewall.deny_port', { port: fwPort, protocol: fwProtocol })"
            >
              Deny port
            </button>
          </div>
        </div>
      </div>

      <div class="ru-surface ru-panel">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Storage &amp; Docker</h2>
        </div>
        <div class="ru-panel__body">
          <p class="ru-meta">Runs <code class="ru-mono">df -h</code> or a Docker status check on the selected node as an audited job.</p>
          <div class="ru-row-actions">
            <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchInfra('storage.inspect', {})">
              <HardDrive :size="14" aria-hidden="true" />
              Check disk usage
            </button>
            <button type="button" class="ru-btn ru-btn--secondary" @click="dispatchInfra('docker.status', {})">
              Docker status
            </button>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

