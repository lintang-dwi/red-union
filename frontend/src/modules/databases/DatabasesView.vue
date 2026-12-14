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
  dbPassword.value = "";
}

function submitDropDatabase(): void {
  const name = dbName.value.trim();
  if (!name) return;
  if (!window.confirm(`Drop database '${name}'?`)) return;
  void dispatchDb("database.drop", { engine: engine.value, database_name: name });
}

const ALLOWED_PRIVILEGES = [
  "SELECT",
  "INSERT",
  "UPDATE",
  "DELETE",
  "CREATE",
  "DROP",
  "ALTER",
  "INDEX",
  "ALL PRIVILEGES",
] as const;

const newPassword = ref("");
const privDatabase = ref("");
const selectedPrivileges = ref<string[]>(["SELECT", "INSERT", "UPDATE", "DELETE"]);
const pmaWebserver = ref<"nginx" | "apache">("nginx");
const pmaPhpVersion = ref("8.3");
const pmaBindMode = ref<"loopback" | "https">("loopback");
const pmaDomain = ref("");

function submitInstallPhpMyAdmin(): void {
  void dispatchDb("package.install", { manifest_id: "phpmyadmin" });
}

function submitConfigurePhpMyAdmin(): void {
  if (pmaBindMode.value === "https" && !pmaDomain.value.trim()) {
    errorMsg.value = "Enter an HTTPS domain when bind mode is 'https'.";
    return;
  }
  void dispatchDb("phpmyadmin.configure", {
    webserver: pmaWebserver.value,
    php_version: pmaPhpVersion.value,
    bind_mode: pmaBindMode.value,
    domain: pmaBindMode.value === "https" ? pmaDomain.value.trim() : null,
  });
}

function submitUninstallPhpMyAdmin(): void {
  if (!window.confirm("Uninstall Red Union phpMyAdmin configuration? User databases will not be deleted.")) {
    return;
  }
  void dispatchDb("phpmyadmin.uninstall", {});
}

function submitSetPassword(): void {
  if (!dbUsername.value.trim() || newPassword.value.length < 8) {
    errorMsg.value = "Enter a username and a new password of at least 8 characters.";
    return;
  }
  void dispatchDb("database.user_set_password", {
    engine: engine.value,
    username: dbUsername.value.trim(),
    host: dbHost.value.trim() || "localhost",
    password: newPassword.value,
  });
  newPassword.value = "";
}

function submitPrivileges(action: "grant" | "revoke"): void {
  if (!dbUsername.value.trim() || !privDatabase.value.trim() || selectedPrivileges.value.length === 0) {
    errorMsg.value = "Enter a username, target database, and select at least one privilege.";
    return;
  }
  const op = action === "grant" ? "database.grant_privileges" : "database.revoke_privileges";
  void dispatchDb(op, {
    engine: engine.value,
    username: dbUsername.value.trim(),
    host: dbHost.value.trim() || "localhost",
    database_name: privDatabase.value.trim(),
    privileges: selectedPrivileges.value,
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
            @click="submitDropDatabase"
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

      <form class="ru-surface ru-card" @submit.prevent="submitSetPassword">
        <h2 class="ru-section-title">Change User Password</h2>
        <input
          v-model="dbUsername"
          type="text"
          class="ru-input"
          placeholder="Username"
        />
        <input
          v-model="dbHost"
          type="text"
          class="ru-input"
          placeholder="Host (localhost, 127.0.0.1, or %)"
        />
        <input
          v-model="newPassword"
          type="password"
          class="ru-input"
          placeholder="New password (min 8 characters)"
        />
        <button type="submit" class="ru-btn ru-btn--dark">Update Password</button>
      </form>

      <div class="ru-surface ru-card">
        <h2 class="ru-section-title">User Privileges</h2>
        <input
          v-model="dbUsername"
          type="text"
          class="ru-input"
          placeholder="Username"
        />
        <input
          v-model="privDatabase"
          type="text"
          class="ru-input"
          placeholder="Target database"
        />
        <div style="display: flex; flex-wrap: wrap; gap: 0.5rem;">
          <label v-for="priv in ALLOWED_PRIVILEGES" :key="priv" style="display: inline-flex; align-items: center; gap: 0.25rem; font-size: 0.85rem;">
            <input v-model="selectedPrivileges" type="checkbox" :value="priv" />
            <span>{{ priv }}</span>
          </label>
        </div>
        <div class="ru-card__actions">
          <button type="button" class="ru-btn ru-btn--primary" @click="submitPrivileges('grant')">Grant</button>
          <button type="button" class="ru-btn ru-btn--ghost" @click="submitPrivileges('revoke')">Revoke</button>
        </div>
      </div>

      <div class="ru-surface ru-card">
        <h2 class="ru-section-title">phpMyAdmin (Post-MVP)</h2>
        <select v-model="pmaWebserver" class="ru-select">
          <option value="nginx">Nginx</option>
          <option value="apache">Apache</option>
        </select>
        <select v-model="pmaPhpVersion" class="ru-select">
          <option value="8.2">PHP 8.2</option>
          <option value="8.3">PHP 8.3</option>
          <option value="8.4">PHP 8.4</option>
        </select>
        <select v-model="pmaBindMode" class="ru-select">
          <option value="loopback">Loopback Only (127.0.0.1)</option>
          <option value="https">Explicit HTTPS Domain</option>
        </select>
        <input
          v-if="pmaBindMode === 'https'"
          v-model="pmaDomain"
          type="text"
          class="ru-input"
          placeholder="HTTPS domain (e.g. pma.example.com)"
        />
        <div class="ru-card__actions">
          <button type="button" class="ru-btn ru-btn--dark" @click="submitInstallPhpMyAdmin">Install</button>
          <button type="button" class="ru-btn ru-btn--primary" @click="submitConfigurePhpMyAdmin">Configure</button>
          <button type="button" class="ru-btn ru-btn--ghost" @click="submitUninstallPhpMyAdmin">Uninstall</button>
        </div>
      </div>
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
