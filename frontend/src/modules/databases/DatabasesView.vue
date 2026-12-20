<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import RuPageHeader from "@/components/ui/RuPageHeader.vue";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { RedisKeyEntry } from "@/types/api";

type DbTab = "mysql" | "mariadb" | "postgresql" | "redis";

const fleet = useFleetStore();
const activeTab = ref<DbTab>("mysql");
const searchQuery = ref("");
const feedback = ref<string | null>(null);
const errorMsg = ref<string | null>(null);

const dbTabs: Array<{ id: DbTab; label: string }> = [
  { id: "mysql", label: "MySQL" },
  { id: "mariadb", label: "MariaDB" },
  { id: "postgresql", label: "PostgreSQL" },
  { id: "redis", label: "Redis" },
];

/* ---------- SQL engine operations (typed jobs) ---------- */
const dbName = ref("");
const dbUsername = ref("");
const dbPassword = ref("");
const dbHost = ref("localhost");
const dbPrivileges = ref("ALL PRIVILEGES");
const busyAction = ref<string | null>(null);

async function dispatchDb(
  action: string,
  operation: string,
  parameters: Record<string, unknown>,
): Promise<void> {
  const target = fleet.targetNodeForAction;
  if (!target) {
    errorMsg.value = "No target node selected.";
    return;
  }
  busyAction.value = action;
  feedback.value = null;
  errorMsg.value = null;
  try {
    const res = await fleet.dispatchJob({
      node_id: target.id,
      operation,
      parameters: { engine: activeTab.value, ...parameters },
    });
    feedback.value = `Queued ${operation} (job ${res.job.id}) on ${target.hostname}.`;
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to dispatch database job.";
  } finally {
    busyAction.value = null;
  }
}

const showAddDbModal = ref(false);
const phpMyAdminUrl = computed(() => {
  const host = typeof window !== "undefined" ? window.location.hostname : "127.0.0.1";
  return `http://${host}:8088/`;
});
interface TrackedDatabase {
  name: string;
  username: string;
  host: string;
  engine: DbTab;
}
const trackedDatabases = ref<TrackedDatabase[]>([]);

async function loadDatabases(): Promise<void> {
  if (!fleet.authToken || activeTab.value === "redis") return;
  try {
    const res = await controlPlaneApi.listDatabases(fleet.authToken, {
      node_id: fleet.targetNodeForAction?.id,
      engine: activeTab.value,
    });
    trackedDatabases.value = res.databases.map((d) => ({
      name: d.database_name,
      username: d.username,
      host: d.host,
      engine: (d.engine as DbTab) || activeTab.value,
    }));
  } catch {
    // Keep current list on transient error.
  }
}

watch(
  [() => fleet.targetNodeForAction?.id, activeTab],
  ([, tab]) => {
    if (tab !== "redis") {
      void loadDatabases();
    }
  },
  { immediate: true },
);
const filteredDatabases = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  return trackedDatabases.value.filter(
    (d) =>
      d.engine === activeTab.value &&
      (!q || d.name.toLowerCase().includes(q) || d.username.toLowerCase().includes(q)),
  );
});

async function submitCreateDatabase(): Promise<void> {
  const name = dbName.value.trim();
  if (!name) {
    errorMsg.value = "Database name is required.";
    return;
  }
  await dispatchDb("create-db", "database.create", { database_name: name });
  if (dbUsername.value.trim() && dbPassword.value) {
    await dispatchDb("create-user", "database.user_create", {
      username: dbUsername.value.trim(),
      password: dbPassword.value,
      host: dbHost.value.trim() || "localhost",
      database_name: name,
    });
  }
  await loadDatabases();
  dbName.value = "";
  dbUsername.value = "";
  dbPassword.value = "";
  showAddDbModal.value = false;
}

async function dropDatabaseByName(name: string): Promise<void> {
  await dispatchDb(`drop-${name}`, "database.drop", { database_name: name });
  await loadDatabases();
}

function submitDropDatabase(): void {
  const name = dbName.value.trim();
  if (!name) {
    errorMsg.value = "Database name is required.";
    return;
  }
  void dispatchDb("drop-db", "database.drop", { database_name: name });
}

function submitDropUser(): void {
  const username = dbUsername.value.trim();
  if (!username) {
    errorMsg.value = "Username is required.";
    return;
  }
  void dispatchDb("drop-user", "database.user_drop", {
    username,
    host: dbHost.value.trim() || "localhost",
  });
}

function submitSetPassword(): void {
  const username = dbUsername.value.trim();
  if (!username || !dbPassword.value) {
    errorMsg.value = "Username and new password are required.";
    return;
  }
  void dispatchDb("set-password", "database.user_set_password", {
    username,
    password: dbPassword.value,
  });
}

function submitGrant(): void {
  const name = dbName.value.trim();
  const username = dbUsername.value.trim();
  if (!name || !username) {
    errorMsg.value = "Database name and username are required.";
    return;
  }
  void dispatchDb("grant", "database.grant_privileges", {
    database_name: name,
    username,
    privileges: dbPrivileges.value.split(",").map((p) => p.trim()).filter(Boolean),
  });
}

function submitRevoke(): void {
  const name = dbName.value.trim();
  const username = dbUsername.value.trim();
  if (!name || !username) {
    errorMsg.value = "Database name and username are required.";
    return;
  }
  void dispatchDb("revoke", "database.revoke_privileges", {
    database_name: name,
    username,
    privileges: dbPrivileges.value.split(",").map((p) => p.trim()).filter(Boolean),
  });
}

/* ---------- Redis key browser (real REST API) ---------- */
const redisDbIndex = ref(0);
const redisKeys = ref<RedisKeyEntry[]>([]);
const redisLoading = ref(false);
const showRedisAdd = ref(false);
const redisKeyInput = ref("");
const redisValueInput = ref("");
const redisTtlInput = ref<number | null>(null);
let redisAbort: AbortController | null = null;

async function loadRedisKeys(): Promise<void> {
  if (!fleet.authToken) {
    redisKeys.value = [];
    return;
  }
  redisAbort?.abort();
  redisAbort = new AbortController();
  redisLoading.value = true;
  try {
    const res = await controlPlaneApi.listRedisKeys(
      fleet.authToken,
      redisDbIndex.value,
      searchQuery.value.trim() || undefined,
      redisAbort.signal,
    );
    redisKeys.value = res.keys;
  } catch (err) {
    if (err instanceof DOMException && err.name === "AbortError") return;
    errorMsg.value = err instanceof Error ? err.message : "Failed to load Redis keys.";
  } finally {
    redisLoading.value = false;
  }
}

async function submitAddRedisKey(): Promise<void> {
  if (!fleet.authToken) {
    errorMsg.value = "Sign in to manage Redis keys.";
    return;
  }
  const key = redisKeyInput.value.trim();
  if (!key) {
    errorMsg.value = "Key is required.";
    return;
  }
  feedback.value = null;
  errorMsg.value = null;
  try {
    await controlPlaneApi.setRedisKey(fleet.authToken, {
      db: redisDbIndex.value,
      key,
      value: redisValueInput.value,
      ttl: redisTtlInput.value && redisTtlInput.value > 0 ? redisTtlInput.value : null,
    });
    redisKeyInput.value = "";
    redisValueInput.value = "";
    redisTtlInput.value = null;
    feedback.value = `Saved key '${key}' in DB${redisDbIndex.value}.`;
    void loadRedisKeys();
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to add Redis key.";
  }
}

async function deleteRedisKey(key: string): Promise<void> {
  if (!fleet.authToken) return;
  try {
    await controlPlaneApi.deleteRedisKey(fleet.authToken, redisDbIndex.value, key);
    feedback.value = `Deleted key '${key}' from DB${redisDbIndex.value}.`;
    void loadRedisKeys();
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to delete Redis key.";
  }
}

watch(activeTab, (tab) => {
  feedback.value = null;
  errorMsg.value = null;
  if (tab === "redis") {
    void loadRedisKeys();
  }
});

watch(redisDbIndex, () => {
  void loadRedisKeys();
});

onMounted(() => {
  if (activeTab.value === "redis") {
    void loadRedisKeys();
  }
});

onBeforeUnmount(() => {
  redisAbort?.abort();
});
</script>

<template>
  <section class="ru-page">
    <RuPageHeader
      title="Databases"
      subtitle="Database engines and Redis keys — all changes run as typed, audited jobs."
    >
      <div class="ru-chips">
        <span class="ru-chip">
          <span class="ru-chip__dot ru-chip__dot--brand" aria-hidden="true" />
          Node: <strong class="ru-mono">{{ fleet.targetNodeForAction ? fleet.targetNodeForAction.hostname : "no node" }}</strong>
        </span>
      </div>
    </RuPageHeader>

    <div class="ru-seg" role="tablist" aria-label="Database engines">
      <button
        v-for="tab in dbTabs"
        :key="tab.id"
        type="button"
        role="tab"
        class="ru-seg__btn"
        :class="{ 'ru-seg__btn--active': activeTab === tab.id }"
        :aria-selected="activeTab === tab.id"
        @click="activeTab = tab.id"
      >
        {{ tab.label }}
      </button>
    </div>

    <div v-if="feedback" class="ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <!-- SQL engines: aaPanel-style database list + Add DB modal -->
    <template v-if="activeTab !== 'redis'">
      <div class="ru-surface ru-panel">
        <div class="ru-panel__header" style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap;">
          <div class="ru-row-actions">
            <button
              type="button"
              class="ru-btn ru-btn--primary"
              @click="showAddDbModal = true"
            >
              + Add DB
            </button>
            <a
              v-if="activeTab === 'mysql' || activeTab === 'mariadb'"
              :href="phpMyAdminUrl"
              target="_blank"
              rel="noopener noreferrer"
              class="ru-btn ru-btn--secondary"
            >
              phpMyAdmin
            </a>
          </div>
          <input
            v-model="searchQuery"
            type="search"
            class="ru-input"
            style="max-width:240px;"
            placeholder="Database search"
          />
        </div>
        <div class="ru-table-wrap">
          <table class="ru-table">
            <thead>
              <tr>
                <th>Database name</th>
                <th>Username</th>
                <th>Host</th>
                <th>Engine</th>
                <th style="text-align:right;">Operate</th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="filteredDatabases.length === 0">
                <td colspan="5" style="text-align:center;padding:28px;color:var(--color-text-muted);">
                  No databases found. Click <strong>+ Add DB</strong> to create a database on the selected node.
                </td>
              </tr>
              <tr v-for="db in filteredDatabases" :key="`${db.engine}-${db.name}`">
                <td class="ru-mono">{{ db.name }}</td>
                <td class="ru-mono">{{ db.username }}</td>
                <td class="ru-mono">{{ db.host }}</td>
                <td>{{ db.engine.toUpperCase() }}</td>
                <td style="text-align:right;">
                  <div class="ru-row-actions" style="justify-content:flex-end;">
                    <a
                      v-if="activeTab === 'mysql' || activeTab === 'mariadb'"
                      :href="phpMyAdminUrl"
                      target="_blank"
                      rel="noopener noreferrer"
                      class="ru-btn ru-btn--ghost"
                    >
                      phpMyAdmin
                    </a>
                    <button
                      type="button"
                      class="ru-btn ru-btn--danger"
                      :disabled="busyAction !== null"
                      @click="dropDatabaseByName(db.name)"
                    >
                      Delete
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <div v-if="showAddDbModal" class="ru-modal-backdrop" @click.self="showAddDbModal = false">
        <form class="ru-surface ru-panel" style="width:100%;max-width:460px;" @submit.prevent="submitCreateDatabase">
          <div class="ru-panel__header" style="display:flex;justify-content:space-between;align-items:center;">
            <h2 class="ru-panel__title">Add Database ({{ activeTab.toUpperCase() }})</h2>
            <button type="button" class="ru-btn ru-btn--ghost" @click="showAddDbModal = false">Close</button>
          </div>
          <div class="ru-panel__body">
            <div class="ru-field">
              <label class="ru-field__label" for="db-name">Database name</label>
              <input id="db-name" v-model="dbName" type="text" class="ru-input ru-mono" placeholder="app_db" />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="db-user">Username (optional)</label>
              <input id="db-user" v-model="dbUsername" type="text" class="ru-input ru-mono" placeholder="app_user" />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="db-pass">Password (optional)</label>
              <input id="db-pass" v-model="dbPassword" type="password" class="ru-input" placeholder="********" />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="db-host">Host</label>
              <input id="db-host" v-model="dbHost" type="text" class="ru-input ru-mono" />
            </div>
            <div class="ru-row-actions">
              <button type="button" class="ru-btn ru-btn--secondary" @click="showAddDbModal = false">Cancel</button>
              <button type="submit" class="ru-btn ru-btn--primary" :disabled="busyAction !== null">Confirm</button>
            </div>
          </div>
        </form>
      </div>

      <div class="ru-grid">
        <div class="ru-surface ru-panel">
          <div class="ru-panel__header">
            <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Users &amp; privileges</h2>
          </div>
          <div class="ru-panel__body">
            <div class="ru-form-grid">
              <div class="ru-field">
                <label class="ru-field__label" for="priv-db">Database</label>
                <input id="priv-db" v-model="dbName" type="text" class="ru-input ru-mono" placeholder="app_db" />
              </div>
              <div class="ru-field">
                <label class="ru-field__label" for="priv-user">Username</label>
                <input id="priv-user" v-model="dbUsername" type="text" class="ru-input ru-mono" placeholder="app_user" />
              </div>
              <div class="ru-field">
                <label class="ru-field__label" for="priv-list">Privileges (comma separated)</label>
                <input id="priv-list" v-model="dbPrivileges" type="text" class="ru-input ru-mono" />
              </div>
              <div class="ru-field">
                <label class="ru-field__label" for="priv-pass">New password (for set password)</label>
                <input id="priv-pass" v-model="dbPassword" type="password" class="ru-input" placeholder="********" />
              </div>
            </div>
            <div class="ru-row-actions">
              <button type="button" class="ru-btn ru-btn--secondary" :disabled="busyAction !== null" @click="submitGrant">Grant</button>
              <button type="button" class="ru-btn ru-btn--secondary" :disabled="busyAction !== null" @click="submitRevoke">Revoke</button>
              <button type="button" class="ru-btn ru-btn--secondary" :disabled="busyAction !== null" @click="submitSetPassword">Set password</button>
            </div>
          </div>
        </div>

        <div class="ru-surface ru-panel">
          <div class="ru-panel__header">
            <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Danger zone</h2>
          </div>
          <div class="ru-panel__body">
            <p class="ru-meta">
              Destructive operations are dispatched as audited jobs. Verify the names before running them.
            </p>
            <div class="ru-row-actions">
              <button
                type="button"
                class="ru-btn ru-btn--danger"
                :disabled="busyAction !== null || !dbName.trim()"
                @click="submitDropDatabase"
              >
                Drop database
              </button>
              <button
                type="button"
                class="ru-btn ru-btn--danger"
                :disabled="busyAction !== null || !dbUsername.trim()"
                @click="submitDropUser"
              >
                Drop user
              </button>
            </div>
          </div>
        </div>
      </div>
    </template>

    <!-- Redis: real key browser -->
    <template v-else>
      <div class="ru-toolbar">
        <div class="ru-row-actions">
          <label class="ru-eyebrow" for="redis-db">Logical DB</label>
          <select id="redis-db" v-model.number="redisDbIndex" class="ru-select">
            <option v-for="idx in 16" :key="idx - 1" :value="idx - 1">DB{{ idx - 1 }}</option>
          </select>
          <input
            v-model="searchQuery"
            type="text"
            class="ru-input ru-search"
            placeholder="Search keys"
            aria-label="Search Redis keys"
            @keyup.enter="loadRedisKeys"
          />
          <button type="button" class="ru-btn ru-btn--secondary" :disabled="redisLoading" @click="loadRedisKeys">
            {{ redisLoading ? "Loading..." : "Load keys" }}
          </button>
          <button type="button" class="ru-btn ru-btn--primary" @click="showRedisAdd = true">+ Add key</button>
        </div>
      </div>

      <div v-if="!redisLoading && redisKeys.length === 0" class="ru-state-box">
        <p class="ru-state-box__title">No keys in DB{{ redisDbIndex }}</p>
        <p class="ru-state-box__desc">Load keys to browse, or add a new key.</p>
      </div>

      <div v-else class="ru-table-wrap">
        <table class="ru-table">
          <thead>
            <tr>
              <th>Key</th>
              <th>Value</th>
              <th>Type</th>
              <th>TTL</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="item in redisKeys" :key="item.key">
              <td class="ru-mono">{{ item.key }}</td>
              <td class="ru-mono ru-cell-value">{{ item.value }}</td>
              <td class="ru-mono">{{ item.type }}</td>
              <td class="ru-mono">{{ item.ttl < 0 ? "Permanent" : `${item.ttl}s` }}</td>
              <td class="ru-table__num">
                <button type="button" class="ru-btn ru-btn--secondary ru-btn--sm" @click="deleteRedisKey(item.key)">
                  Delete
                </button>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </template>

    <div
      v-if="showRedisAdd"
      class="ru-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Add Redis key"
      @click.self="showRedisAdd = false"
    >
      <div class="ru-surface ru-modal">
        <header class="ru-modal__header">
          <h2 class="ru-modal__title">Add Redis key</h2>
          <button type="button" class="ru-btn ru-btn--secondary ru-btn--sm" @click="showRedisAdd = false">Close</button>
        </header>
        <form class="ru-modal__body" @submit.prevent="submitAddRedisKey">
          <div class="ru-kv-grid">
            <label class="ru-kv-label" for="redis-key">Key</label>
            <input id="redis-key" v-model="redisKeyInput" type="text" class="ru-input ru-mono" required />
            <label class="ru-kv-label" for="redis-value">Value</label>
            <textarea id="redis-value" v-model="redisValueInput" rows="3" class="ru-input ru-mono" />
            <label class="ru-kv-label" for="redis-ttl">TTL (seconds, empty = permanent)</label>
            <input id="redis-ttl" v-model.number="redisTtlInput" type="number" min="0" class="ru-input ru-mono" />
          </div>
          <div class="ru-row-actions ru-modal__footer">
            <button type="button" class="ru-btn ru-btn--secondary" @click="showRedisAdd = false">Cancel</button>
            <button type="submit" class="ru-btn ru-btn--primary">Save key</button>
          </div>
        </form>
      </div>
    </div>
  </section>
</template>

<style scoped>
.ru-cell-value {
  max-width: 360px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
