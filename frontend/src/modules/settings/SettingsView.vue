<script setup lang="ts">
import { onMounted } from "vue";
import { Activity, Shield, Tag, Terminal } from "lucide-vue-next";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();

onMounted(() => {
  if (fleet.authToken) {
    void fleet.loadAuditEvents();
  }
});
</script>

<template>
  <section class="ru-page">
    <RuPageHeader
      title="Settings"
      subtitle="Session authentication, RBAC role status, Control Plane diagnostics, and the audit trail."
    />

    <div class="ru-bento-4">
      <div class="ru-tile ru-tile--hero">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Role &amp; Access</span>
          <span class="ru-tile__icon" aria-hidden="true"><Shield :size="16" /></span>
        </div>
        <div class="ru-tile__value ru-tile__value--sm">
          {{ fleet.currentUser ? fleet.currentUser.role.toUpperCase() : "GUEST" }}
        </div>
        <div class="ru-tile__sub ru-mono">
          Signed in as {{ fleet.currentUser?.username ?? "—" }}
        </div>
      </div>

      <div class="ru-tile ru-tile--accent">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Control Plane</span>
          <span class="ru-tile__icon" aria-hidden="true"><Activity :size="16" /></span>
        </div>
        <div class="ru-tile__value ru-tile__value--sm">
          {{ fleet.health?.status === "ok" ? "Online" : (fleet.health?.status ?? "Offline") }}
        </div>
        <div class="ru-tile__sub ru-mono">{{ fleet.health?.service ?? "red-union-control-plane" }}</div>
      </div>

      <div class="ru-tile">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Version</span>
          <span class="ru-tile__icon" aria-hidden="true"><Tag :size="16" /></span>
        </div>
        <div class="ru-tile__value ru-tile__value--sm ru-mono">
          v{{ fleet.health?.version ?? "0.1.0" }}
        </div>
        <div class="ru-tile__sub">Static Vue + Rust monolith</div>
      </div>

      <div class="ru-tile">
        <div class="ru-tile__top">
          <span class="ru-tile__eyebrow">Audit Events</span>
          <span class="ru-tile__icon" aria-hidden="true"><Terminal :size="16" /></span>
        </div>
        <div class="ru-tile__value">{{ fleet.auditEvents.length }}</div>
        <div class="ru-tile__sub">Hash-chained SQLite WAL</div>
      </div>
    </div>

    <div class="ru-grid">
      <section class="ru-surface ru-panel">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Authentication &amp; RBAC</h2>
        </div>
        <div class="ru-panel__body">
          <div class="ru-session-row">
            <div>
              Signed in as <strong class="ru-mono">{{ fleet.currentUser?.username ?? "—" }}</strong>
              <span
                v-if="fleet.currentUser"
                class="ru-badge ru-role-gap"
                :class="fleet.currentUser.role === 'admin' ? 'ru-badge--role-master' : 'ru-badge--role-agent'"
              >
                {{ fleet.currentUser.role.toUpperCase() }}
              </span>
            </div>
            <button type="button" class="ru-btn ru-btn--secondary" @click="fleet.logout()">
              Sign out
            </button>
          </div>
        </div>
      </section>

      <section class="ru-surface ru-panel">
        <div class="ru-panel__header">
          <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Control Plane</h2>
        </div>
        <div class="ru-panel__body">
          <dl class="ru-dl">
            <div class="ru-dl__row">
              <dt>Status</dt>
              <dd>
                <span
                  class="ru-badge"
                  :class="fleet.health?.status === 'ok' ? 'ru-badge--healthy' : 'ru-badge--critical'"
                >
                  <span class="ru-badge__dot" aria-hidden="true" />
                  {{ fleet.health?.status ?? "unreachable" }}
                </span>
              </dd>
            </div>
            <div class="ru-dl__row">
              <dt>Service</dt>
              <dd class="ru-mono">{{ fleet.health?.service ?? "—" }}</dd>
            </div>
            <div class="ru-dl__row">
              <dt>Version</dt>
              <dd class="ru-mono">{{ fleet.health?.version ?? "—" }}</dd>
            </div>
          </dl>
        </div>
      </section>
    </div>

    <section class="ru-surface ru-panel">
      <div class="ru-panel__header">
        <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Audit trail</h2>
      </div>
      <div class="ru-panel__body">
        <div v-if="!fleet.currentUser" class="ru-state-box ru-state-box--flush">
          <p class="ru-state-box__title">Sign in required</p>
          <p class="ru-state-box__desc">
            Sign in as Operator or Admin to inspect sanitized Control Plane audit events.
          </p>
        </div>
        <div v-else-if="fleet.auditEvents.length === 0" class="ru-state-box ru-state-box--flush">
          <p class="ru-state-box__title">No audit events recorded yet</p>
          <p class="ru-state-box__desc">
            Every privileged operation and enrollment event is recorded here.
          </p>
        </div>
        <div v-else class="ru-table-wrap ru-table-wrap--flush">
          <table class="ru-table">
            <thead>
              <tr>
                <th>Timestamp</th>
                <th>Actor</th>
                <th>Operation</th>
                <th>Outcome</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="ev in fleet.auditEvents" :key="ev.id">
                <td class="ru-mono ru-muted">{{ ev.created_at }}</td>
                <td class="ru-mono">{{ ev.actor }}</td>
                <td class="ru-mono">{{ ev.operation }}</td>
                <td>
                  <span
                    class="ru-badge"
                    :class="ev.outcome === 'succeeded' ? 'ru-badge--healthy' : 'ru-badge--critical'"
                  >
                    {{ ev.outcome }}
                  </span>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </section>
  </section>
</template>

<style scoped>
.ru-session-row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  flex-wrap: wrap;
  justify-content: space-between;
  width: 100%;
}

.ru-role-gap {
  margin-left: var(--space-2);
}
</style>
