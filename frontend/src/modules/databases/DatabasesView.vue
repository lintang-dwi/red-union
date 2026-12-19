<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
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
const engineAction = ref<"status" | "start" | "stop" | "reload" | "restart" | "enable" | "disable">("status");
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

function submitCreateDatabase(): void {
  const name = dbName.value.trim();
  if (!name) {
    errorMsg.value = "Database name is required.";
    return;
  }
  void dispatchDb("create-db", "database.create", { database_name: name });
}

function submitCreateUser(): void {
  const username = dbUsername.value.trim();
  if (!username || !dbPassword.value) {
    errorMsg.value = "Username and password are required.";
    return;
  }
  void dispatchDb("create-user", "database.user_create", {
    username,
    password: dbPassword.value,
    host: dbHost.value.trim() || "localhost",
    database_name: dbName.value.trim() || null,
  });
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
    <header class="ru-page__header">
      <div>
        <h1 class="ru-page-title">Databases</h1>
        <p class="ru-page-subtitle">
          Database engines and Redis keys on
          <strong class="ru-mono">
            {{ fleet.targetNodeForAction ? fleet.targetNodeForAction.hostname : "no node" }}
          </strong>
          — all changes run as typed, audited jobs.
        </p>
      </div>
    </header>

    <div class="ru-tabs" role="tablist" aria-label="Database engines">
      <button
        v-for="tab in dbTabs"
        :key="tab.id"
        type="button"
        role="tab"
        class="ru-tab"
        :class="{ 'ru-tab--active': activeTab === tab.id }"
        :aria-selected="activeTab === tab.id"
        @click="activeTab = tab.id"
      >
        {{ tab.label }}
      </button>
    </div>

    <div v-if="feedback" class="ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

    <!-- SQL engines: typed job operations -->
    <template v-if="activeTab !== 'redis'">
      <div class="ru-grid">
        <form class="ru-surface ru-panel" @submit.prevent="submitCreateDatabase">
          <div class="ru-panel__header">
            <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Create database</h2>
          </div>
          <div class="ru-panel__body">
            <div class="ru-field">
              <label class="ru-field__label" for="db-name">Database name</label>
              <input id="db-name" v-model="dbName" type="text" class="ru-input ru-mono" placeholder="app_db" />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="db-user">Username (optional, grants access to this database)</label>
              <input id="db-user" v-model="dbUsername" type="text" class="ru-input ru-mono" placeholder="app_user" />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="db-pass">Password (optional, creates the user)</label>
              <input id="db-pass" v-model="dbPassword" type="password" class="ru-input" placeholder="********" />
            </div>
            <div class="ru-field">
              <label class="ru-field__label" for="db-host">User host</label>
              <input id="db-host" v-model="dbHost" type="text" class="ru-input ru-mono" />
            </div>
            <div class="ru-row-actions">
              <button
                type="submit"
                class="ru-btn ru-btn--primary"
                :disabled="busyAction !== null"
              >
                Create database
              </button>
              <button
                v-if="dbUsername.trim() && dbPassword"
                type="button"
                class="ru-btn ru-btn--secondary"
                :disabled="busyAction !== null"
                @click="submitCreateUser"
              >
                Create user
              </button>
            </div>
          </div>
        </form>

        <div class="ru-surface ru-panel">
          <div class="ru-panel__header">
            <h2 class="ru-panel__title"><span class="ru-slash" aria-hidden="true">/</span> Engine service</h2>
          </div>
          <div class="ru-panel__body">
            <div class="ru-field">
              <label class="ru-field__label" for="engine-action">Service action</label>
              <select id="engine-action" v-model="engineAction" class="ru-select">
                <option value="status">Status</option>
                <option value="start">Start</option>
                <option value="stop">Stop</option>
                <option value="reload">Reload</option>
                <option value="restart">Restart</option>
                <option value="enable">Enable at boot</option>
                <option value="disable">Disable at boot</option>
              </select>
            </div>
            <div class="ru-row-actions">
              <button
                type="button"
                class="ru-btn ru-btn--dark"
                :disabled="busyAction !== null"
                @click="dispatchDb('service', 'database.manage_service', { action: engineAction })"
              >
                Run service action
              </button>
              <button
                type="button"
                class="ru-btn ru-btn--secondary"
                :disabled="busyAction !== null"
                @click="dispatchDb('install', 'database.install_engine', {})"
              >
                Install engine
              </button>
            </div>
            <p class="ru-meta">Installs the {{ dbTabs.find((t) => t.id === activeTab)?.label }} server packages on the selected node if they are missing.</p>
          </div>
        </div>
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
