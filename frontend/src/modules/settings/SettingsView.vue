<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const username = ref("");
const password = ref("");
const authError = ref<string | null>(null);
const signingIn = ref(false);

async function submitLogin(): Promise<void> {
  authError.value = null;
  signingIn.value = true;
  try {
    await fleet.login(username.value.trim(), password.value);
    password.value = "";
    await fleet.loadAuditEvents();
  } catch (err) {
    authError.value = err instanceof Error ? err.message : "Sign-in failed.";
  } finally {
    signingIn.value = false;
  }
}

onMounted(() => {
  if (fleet.authToken) {
    void fleet.loadAuditEvents();
  }
});
</script>

<template>
  <section class="ru-page">
    <header>
      <h1 class="ru-page-title">Settings</h1>
      <p class="ru-page-subtitle">
        Control Plane session authentication, RBAC role status, and append-only audit trail.
      </p>
    </header>

    <div class="ru-surface ru-settings-card">
      <h2 class="ru-section-title">Authentication & RBAC</h2>
      <div v-if="authError" class="ru-alert" role="alert">{{ authError }}</div>

      <div v-if="fleet.currentUser" class="ru-session-row">
        <div>
          Signed in as <strong class="ru-mono">{{ fleet.currentUser.username }}</strong>
          (Role: <strong class="ru-mono">{{ fleet.currentUser.role }}</strong>)
        </div>
        <button type="button" class="ru-btn ru-btn--secondary" @click="fleet.logout()">
          Sign Out
        </button>
      </div>

      <form v-else class="ru-login-form" @submit.prevent="submitLogin">
        <input
          v-model="username"
          type="text"
          class="ru-input"
          placeholder="Username"
          autocomplete="username"
          required
        />
        <input
          v-model="password"
          type="password"
          class="ru-input"
          placeholder="Password"
          autocomplete="current-password"
          required
        />
        <button type="submit" class="ru-btn ru-btn--primary" :disabled="signingIn">
          {{ signingIn ? "Signing in..." : "Sign In" }}
        </button>
      </form>
    </div>

    <div class="ru-surface ru-settings-card">
      <h2 class="ru-section-title">Control Plane Diagnostics</h2>
      <dl class="ru-dl">
        <div class="ru-dl__row">
          <dt>Service</dt>
          <dd class="ru-mono">{{ fleet.health?.service ?? "red-union-control-plane" }}</dd>
        </div>
        <div class="ru-dl__row">
          <dt>Version</dt>
          <dd class="ru-mono">{{ fleet.health?.version ?? "0.1.0" }}</dd>
        </div>
        <div class="ru-dl__row">
          <dt>Database Mode</dt>
          <dd class="ru-mono">SQLite (WAL + busy_timeout 5000ms)</dd>
        </div>
        <div class="ru-dl__row">
          <dt>Master Agent Daemon</dt>
          <dd class="ru-mono">Disabled by architecture invariant (uses local_node)</dd>
        </div>
      </dl>
    </div>

    <section class="ru-audit-section">
      <h2 class="ru-section-title">Audit Trail</h2>
      <div v-if="!fleet.currentUser" class="ru-state-box">
        <p class="ru-state-box__title">Sign in required</p>
        <p class="ru-state-box__desc">
          Sign in as Operator or Admin to inspect sanitized Control Plane audit events.
        </p>
      </div>
      <div v-else-if="fleet.auditEvents.length === 0" class="ru-state-box">
        <p class="ru-state-box__title">No audit events recorded yet</p>
        <p class="ru-state-box__desc">
          Every privileged operation and enrollment event is recorded here.
        </p>
      </div>
      <div v-else class="ru-table-wrap">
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
              <td class="ru-mono">{{ ev.created_at }}</td>
              <td class="ru-mono">{{ ev.actor }}</td>
              <td class="ru-mono">{{ ev.operation }}</td>
              <td>{{ ev.outcome }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-settings-card {
  padding: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-session-row,
.ru-login-form {
  display: flex;
  align-items: center;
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

.ru-dl {
  margin: 0;
  display: flex;
  flex-direction: column;
}

.ru-dl__row {
  display: flex;
  justify-content: space-between;
  gap: var(--space-4);
  padding: var(--space-3) 0;
  border-bottom: 1px solid var(--color-border);
  flex-wrap: wrap;
}

.ru-dl__row:last-child {
  border-bottom: none;
}

.ru-dl dt {
  color: var(--color-text-secondary);
  font-weight: 500;
}

.ru-dl dd {
  margin: 0;
  color: var(--color-text-primary);
}

.ru-audit-section {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}
</style>
