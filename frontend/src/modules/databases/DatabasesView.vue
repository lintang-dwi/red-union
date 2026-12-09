<script setup lang="ts">
import { ref } from "vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const engine = ref<"mariadb" | "mysql" | "postgresql">("mariadb");
const dbName = ref("");
const dbUsername = ref("");
const dbPassword = ref("");
const dbHost = ref("localhost");
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

async function dispatchDb(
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
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch database job.";
  }
}

function submitCreateDatabase(): void {
  if (!dbName.value.trim()) {
    errorMsg.value = "Enter a database name.";
    return;
  }
  void dispatchDb("database.create", {
    engine: engine.value,
    database_name: dbName.value.trim(),
  });
}

function submitCreateUser(): void {
  if (!dbUsername.value.trim() || dbPassword.value.length < 8) {
    errorMsg.value = "Enter a username and a password of at least 8 characters.";
    return;
  }
  void dispatchDb("database.user_create", {
    engine: engine.value,
    username: dbUsername.value.trim(),
    host: dbHost.value.trim() || "localhost",
    password: dbPassword.value,
    database_name: dbName.value.trim() || null,
  });
}
</script>

<template>
  <section class="ru-page">
    <header>
      <h1 class="ru-page-title">Databases</h1>
      <p class="ru-page-subtitle">
        Node-local MySQL and MariaDB administration. Customer database data remains on the target hosting node.
      </p>
    </header>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <div class="ru-surface ru-card">
      <div class="ru-card__row">
        <label for="db-engine-select" class="ru-eyebrow">Database Engine</label>
        <select id="db-engine-select" v-model="engine" class="ru-input">
          <option value="mariadb">MariaDB</option>
          <option value="mysql">MySQL</option>
          <option value="postgresql">PostgreSQL</option>
        </select>
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          @click="dispatchDb('database.install_engine', { engine })"
        >
          Install Engine
        </button>
        <button
          type="button"
          class="ru-btn ru-btn--secondary"
          @click="dispatchDb('database.manage_service', { engine, action: 'restart' })"
        >
          Restart Service
        </button>
      </div>
    </div>

    <div class="ru-forms-grid">
      <form class="ru-surface ru-card" @submit.prevent="submitCreateDatabase">
        <h2 class="ru-section-title">Create Local Database</h2>
        <input
          v-model="dbName"
          type="text"
          class="ru-input"
          placeholder="Database name (alphanumeric + underscore)"
        />
        <div class="ru-card__row">
          <button type="submit" class="ru-btn ru-btn--primary">Create Database</button>
          <button
            type="button"
            class="ru-btn ru-btn--secondary"
            @click="dispatchDb('database.drop', { engine, database_name: dbName.trim() })"
          >
            Drop Database
          </button>
        </div>
      </form>

      <form class="ru-surface ru-card" @submit.prevent="submitCreateUser">
        <h2 class="ru-section-title">Create Database User</h2>
        <input
          v-model="dbUsername"
          type="text"
          class="ru-input"
          placeholder="Username (alphanumeric + underscore)"
        />
        <input
          v-model="dbHost"
          type="text"
          class="ru-input"
          placeholder="Host (localhost, 127.0.0.1, or %)"
        />
        <input
          v-model="dbPassword"
          type="password"
          class="ru-input"
          placeholder="Password (min 8 characters)"
        />
        <button type="submit" class="ru-btn ru-btn--dark">Create User</button>
      </form>
    </div>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-forms-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--space-4);
}

.ru-card {
  padding: var(--space-5);
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.ru-card__row {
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

.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
}

@media (max-width: 900px) {
  .ru-forms-grid {
    grid-template-columns: 1fr;
  }
}
</style>
