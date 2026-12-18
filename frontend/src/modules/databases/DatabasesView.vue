<script setup lang="ts">
import { computed, ref } from "vue";
import { useFleetStore } from "@/stores/fleet";

type DbTab = "mysql" | "mariadb" | "redis" | "postgresql";

const fleet = useFleetStore();
const locationHost = typeof window !== "undefined" ? window.location.hostname : "127.0.0.1";
const activeTab = ref<DbTab>("mysql");
const searchQuery = ref("");
const showAddModal = ref(false);

const dbName = ref("");
const dbUsername = ref("");
const dbPassword = ref("");
const dbHost = ref("localhost");
const dbNote = ref("");
const redisKeyInput = ref("");
const redisValueInput = ref("");
const redisTtlInput = ref<number | null>(null);
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

const dbTabs: Array<{ id: DbTab; label: string }> = [
  { id: "mysql", label: "MySQL" },
  { id: "mariadb", label: "MariaDB" },
  { id: "redis", label: "Redis" },
  { id: "postgresql", label: "PgSQL" },
];

const redisDbIndex = ref(0);
const redisKeys = ref<Array<{ key: string; value: string; type: string; ttl: number }>>([]);

async function loadRedisKeys(): Promise<void> {
  try {
    const res = await fetch(
      `/api/v1/redis/keys?db=${redisDbIndex.value}&q=${encodeURIComponent(searchQuery.value)}`,
    );
    if (!res.ok) return;
    const data = (await res.json()) as {
      keys?: Array<{ key: string; value: string; type: string; ttl: number }>;
    };
    redisKeys.value = data.keys ?? [];
  } catch {
    // Ignore transient errors.
  }
}

async function submitAddRedisKey(): Promise<void> {
  const key = redisKeyInput.value.trim();
  if (!key) {
    errorMsg.value = "Key is required.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fetch("/api/v1/redis/keys", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        db: redisDbIndex.value,
        key,
        value: redisValueInput.value,
        ttl: redisTtlInput.value && redisTtlInput.value > 0 ? redisTtlInput.value : null,
      }),
    });
    if (!res.ok) {
      errorMsg.value = "Failed to add Redis key.";
      return;
    }
    redisKeyInput.value = "";
    redisValueInput.value = "";
    redisTtlInput.value = null;
    showAddModal.value = false;
    feedback.value = `Saved key '${key}' in DB${redisDbIndex.value}.`;
    void loadRedisKeys();
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to add Redis key.";
  }
}

async function deleteRedisKey(key: string): Promise<void> {
  await fetch(
    `/api/v1/redis/keys?db=${redisDbIndex.value}&key=${encodeURIComponent(key)}`,
    { method: "DELETE" },
  );
  void loadRedisKeys();
}

const dbRecords = ref<
  Array<{ name: string; username: string; engine: DbTab; location: string; note: string }>
>([]);

const filteredDatabases = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  return dbRecords.value.filter((d) => {
    if (d.engine !== activeTab.value) return false;
    if (!q) return true;
    return (
      d.name.toLowerCase().includes(q) ||
      d.username.toLowerCase().includes(q) ||
      d.note.toLowerCase().includes(q)
    );
  });
});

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

async function submitCreateDatabase(): Promise<void> {
  const name = dbName.value.trim();
  if (!name) {
    errorMsg.value = "Database name is required.";
    return;
  }
  const engineParam = activeTab.value === "mariadb" ? "mariadb" : "mysql";
  await dispatchDb("database.create", {
    engine: engineParam,
    database_name: name,
  });
  if (dbUsername.value.trim() && dbPassword.value) {
    await dispatchDb("database.user_create", {
      engine: engineParam,
      username: dbUsername.value.trim(),
      password: dbPassword.value,
      host: dbHost.value.trim() || "localhost",
      database_name: name,
    });
  }
  if (!errorMsg.value) {
    dbRecords.value.push({
      name,
      username: dbUsername.value.trim() || name,
      engine: activeTab.value,
      location: dbHost.value.trim() || "localhost",
      note: dbNote.value.trim(),
    });
    dbName.value = "";
    dbUsername.value = "";
    dbPassword.value = "";
    dbNote.value = "";
    showAddModal.value = false;
  }
}
</script>

<template>
  <section class="ru-page">
    <nav class="ru-project-tabs" aria-label="Database engines">
      <button
        v-for="tab in dbTabs"
        :key="tab.id"
        type="button"
        class="ru-project-tab"
        :class="{ 'ru-project-tab--active': activeTab === tab.id }"
        @click="activeTab = tab.id"
      >
        {{ tab.label }}
      </button>
    </nav>

    <div class="ru-toolbar">
      <div class="ru-row-actions">
        <button
          v-if="activeTab !== 'redis'"
          type="button"
          class="ru-btn ru-btn--primary"
          @click="showAddModal = true"
        >
          + Add DB
        </button>
        <button
          v-else
          type="button"
          class="ru-btn ru-btn--primary"
          @click="showAddModal = true"
        >
          + Add Key
        </button>
        <button type="button" class="ru-btn ru-btn--secondary" @click="fleet.refreshAll()">
          {{ activeTab === "redis" ? "Refresh" : "Sync all" }}
        </button>
        <a
          v-if="activeTab === 'mysql' || activeTab === 'mariadb'"
          :href="`http://${locationHost}:8088`"
          target="_blank"
          rel="noopener noreferrer"
          class="ru-btn ru-btn--secondary"
        >
          phpMyAdmin
        </a>
      </div>

      <div class="ru-row-actions">
        <input
          v-model="searchQuery"
          type="text"
          class="ru-input"
          :placeholder="activeTab === 'redis' ? 'Search key' : 'Database search'"
        />
      </div>
    </div>

    <div v-if="activeTab === 'redis'" class="ru-redis-dbs">
      <button
        v-for="idx in 16"
        :key="idx - 1"
        type="button"
        class="ru-redis-db-tab"
        :class="{ 'ru-redis-db-tab--active': redisDbIndex === idx - 1 }"
        @click="redisDbIndex = idx - 1"
      >
        DB{{ idx - 1 }} (0)
      </button>
    </div>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <template v-if="activeTab === 'redis'">
      <div v-if="redisKeys.length === 0" class="ru-state-box">
        <p class="ru-state-box__title">No keys in DB{{ redisDbIndex }}</p>
        <p class="ru-state-box__desc">No Data</p>
      </div>
      <div v-else class="ru-table-wrap">
        <table class="ru-table">
          <thead>
            <tr>
              <th>Key</th>
              <th>Value</th>
              <th>Data type</th>
              <th>Data length</th>
              <th>Term of validity</th>
              <th>Operate</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="item in redisKeys" :key="item.key">
              <td class="ru-mono">{{ item.key }}</td>
              <td class="ru-mono">{{ item.value }}</td>
              <td>{{ item.type }}</td>
              <td class="ru-mono">{{ item.value.length }}</td>
              <td>{{ item.ttl < 0 ? "Permanent" : `${item.ttl}s` }}</td>
              <td>
                <button type="button" class="ru-btn ru-btn--secondary" @click="deleteRedisKey(item.key)">
                  Delete
                </button>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </template>

    <template v-else>
    <div v-if="filteredDatabases.length === 0" class="ru-state-box">
      <p class="ru-state-box__title">No databases found</p>
      <p class="ru-state-box__desc">
        Click <strong>+ Add DB</strong> to create a database and user on the selected node.
      </p>
    </div>

    <div v-else class="ru-table-wrap">
      <table class="ru-table">
        <thead>
          <tr>
            <th>Database name</th>
            <th>Username</th>
            <th>Password</th>
            <th>Backup</th>
            <th>Location</th>
            <th>Note</th>
            <th>Operate</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="db in filteredDatabases" :key="db.name">
            <td class="ru-mono"><strong>{{ db.name }}</strong></td>
            <td class="ru-mono">{{ db.username }}</td>
            <td class="ru-mono">********</td>
            <td class="ru-site-meta">Not exist</td>
            <td>{{ db.location }}</td>
            <td class="ru-site-meta">{{ db.note || "-" }}</td>
            <td>
              <div class="ru-row-actions">
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary"
                  @click="dispatchDb('database.drop', { engine: db.engine === 'mariadb' ? 'mariadb' : 'mysql', database_name: db.name })"
                >
                  Delete
                </button>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    </template>

    <div
      v-if="showAddModal"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Add Database"
      @click.self="showAddModal = false"
    >
      <div class="ru-surface ru-modal">
        <header class="ru-modal__header">
          <strong>{{ activeTab === "redis" ? "Add Key" : `Add Database (${activeTab.toUpperCase()})` }}</strong>
          <button type="button" class="ru-btn ru-btn--secondary" @click="showAddModal = false">
            Close
          </button>
        </header>
        <form v-if="activeTab === 'redis'" class="ru-modal__body" @submit.prevent="submitAddRedisKey">
          <div class="ru-kv-grid">
            <label class="ru-kv-label">Database</label>
            <select v-model.number="redisDbIndex" class="ru-select">
              <option v-for="idx in 16" :key="idx - 1" :value="idx - 1">DB{{ idx - 1 }}</option>
            </select>
            <label class="ru-kv-label">Key</label>
            <input v-model="redisKeyInput" type="text" class="ru-input ru-mono" placeholder="Please enter key" required />
            <label class="ru-kv-label">Value</label>
            <textarea v-model="redisValueInput" rows="3" class="ru-input ru-mono" placeholder="Please enter value" />
            <label class="ru-kv-label">Term of validity (sec)</label>
            <input v-model.number="redisTtlInput" type="number" min="0" class="ru-input ru-mono" placeholder="0 or empty = permanent" />
          </div>
          <div class="ru-row-actions">
            <button type="button" class="ru-btn ru-btn--secondary" @click="showAddModal = false">
              Cancel
            </button>
            <button type="submit" class="ru-btn ru-btn--primary">Confirm</button>
          </div>
        </form>
        <form v-else class="ru-modal__body" @submit.prevent="submitCreateDatabase">
          <div class="ru-kv-grid">
            <label class="ru-kv-label">Database name</label>
            <input v-model="dbName" type="text" class="ru-input ru-mono" placeholder="app_db" required />
            <label class="ru-kv-label">Username</label>
            <input v-model="dbUsername" type="text" class="ru-input ru-mono" placeholder="app_user" />
            <label class="ru-kv-label">Password</label>
            <input v-model="dbPassword" type="password" class="ru-input" placeholder="********" />
            <label class="ru-kv-label">Location</label>
            <input v-model="dbHost" type="text" class="ru-input ru-mono" />
            <label class="ru-kv-label">Note</label>
            <input v-model="dbNote" type="text" class="ru-input" placeholder="Optional note" />
          </div>
          <div class="ru-row-actions">
            <button type="button" class="ru-btn ru-btn--secondary" @click="showAddModal = false">
              Cancel
            </button>
            <button type="submit" class="ru-btn ru-btn--primary">Confirm</button>
          </div>
        </form>
      </div>
    </div>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-project-tabs {
  display: flex;
  gap: var(--space-4);
  border-bottom: 1px solid var(--color-border);
  padding-bottom: var(--space-2);
  flex-wrap: wrap;
}

.ru-project-tab {
  background: transparent;
  border: none;
  color: var(--color-text-muted);
  font-size: var(--text-sm);
  font-weight: 600;
  padding: var(--space-2) var(--space-1);
  cursor: pointer;
  border-bottom: 2px solid transparent;
}

.ru-project-tab--active {
  color: var(--color-brand-primary);
  border-bottom-color: var(--color-brand-primary);
}

.ru-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  flex-wrap: wrap;
}

.ru-site-meta {
  font-size: var(--text-xs);
  color: var(--color-text-muted);
}

.ru-modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.72);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--space-4);
  z-index: 50;
}

.ru-modal {
  width: 100%;
  max-width: 520px;
  border-top: 3px solid var(--color-brand-primary);
}

.ru-modal__header {
  padding: var(--space-3) var(--space-4);
  border-bottom: 1px solid var(--color-border);
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.ru-modal__body {
  padding: var(--space-4);
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-kv-grid {
  display: grid;
  grid-template-columns: 140px 1fr;
  gap: var(--space-3);
  align-items: center;
}

.ru-kv-label {
  font-size: var(--text-sm);
  color: var(--color-text-muted);
}

.ru-redis-dbs {
  display: flex;
  gap: var(--space-1);
  flex-wrap: wrap;
}

.ru-redis-db-tab {
  background: var(--color-bg-elevated);
  border: 1px solid var(--color-border);
  color: var(--color-text-muted);
  font-size: var(--text-xs);
  padding: 4px 8px;
  cursor: pointer;
}

.ru-redis-db-tab--active {
  border-color: var(--color-brand-primary);
  color: var(--color-brand-primary);
  font-weight: 600;
}
</style>
