<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Plus, Power, Trash2 } from "lucide-vue-next";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, addReverseProxy, removeReverseProxy, toggleReverseProxy } =
  useSiteSettingsContext();

const showForm = ref(false);
const name = ref("");
const proxyDir = ref("/");
const targetUrl = ref("http://127.0.0.1:");
const cache = ref(false);
const selectedIds = ref<Set<string>>(new Set());
const localError = ref<string | null>(null);

const proxies = computed(() => settings.value?.reverse_proxies ?? []);
const allSelected = computed(
  () => proxies.value.length > 0 && proxies.value.every((p) => selectedIds.value.has(p.id)),
);

watch(proxies, (list) => {
  const valid = new Set(list.map((p) => p.id));
  selectedIds.value = new Set([...selectedIds.value].filter((id) => valid.has(id)));
});

function openForm(): void {
  showForm.value = true;
  name.value = "";
  proxyDir.value = "/";
  targetUrl.value = "http://127.0.0.1:";
  cache.value = false;
  localError.value = null;
}

function toggleRow(id: string): void {
  const next = new Set(selectedIds.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  selectedIds.value = next;
}

function toggleAll(): void {
  if (allSelected.value) {
    selectedIds.value = new Set();
    return;
  }
  selectedIds.value = new Set(proxies.value.map((p) => p.id));
}

async function handleSubmit(): Promise<void> {
  localError.value = null;
  const trimmedName = name.value.trim();
  const dir = proxyDir.value.trim();
  const url = targetUrl.value.trim();
  if (!trimmedName) {
    localError.value = "Name is required.";
    return;
  }
  if (!/^[a-z0-9][a-z0-9._-]{0,63}$/.test(trimmedName)) {
    localError.value =
      "Name must start with a lowercase letter or digit and use only lowercase letters, digits, '.', '_' or '-' (max 64 characters).";
    return;
  }
  if (!dir.startsWith("/") || dir.split("/").includes("..")) {
    localError.value = "Proxy dir must be an absolute path starting with '/' and without '..'.";
    return;
  }
  if (!/^https?:\/\/[^\s]+$/i.test(url)) {
    localError.value = "Target URL must start with http:// or https://.";
    return;
  }
  const ok = await addReverseProxy({
    name: trimmedName,
    proxy_dir: dir,
    target_url: url,
    cache: cache.value,
  });
  if (ok) showForm.value = false;
}

async function handleDelete(id: string): Promise<void> {
  localError.value = null;
  await removeReverseProxy(id);
}

async function handleDeleteSelected(): Promise<void> {
  localError.value = null;
  const ids = [...selectedIds.value];
  if (ids.length === 0) return;
  for (const id of ids) {
    const ok = await removeReverseProxy(id);
    if (!ok) return;
  }
  selectedIds.value = new Set();
}

async function handleToggle(id: string, enabled: boolean): Promise<void> {
  localError.value = null;
  await toggleReverseProxy(id, enabled);
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Reverse proxy</h3>

    <div class="ru-site-actions">
      <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="openForm">
        <Plus :size="14" aria-hidden="true" /> Add reverse proxy
      </button>
    </div>

    <div v-if="showForm" class="ru-site-card ru-site-form-card">
      <div class="ru-site-card__title">Add reverse proxy</div>
      <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>
      <div class="ru-site-form-grid">
        <label class="ru-site-label" for="proxy-name">Name</label>
        <input
          id="proxy-name"
          v-model="name"
          type="text"
          class="ru-input"
          placeholder="api"
          :disabled="busy"
        />
        <label class="ru-site-label" for="proxy-dir">Proxy dir</label>
        <input
          id="proxy-dir"
          v-model="proxyDir"
          type="text"
          class="ru-input ru-mono"
          placeholder="/"
          :disabled="busy"
        />
        <label class="ru-site-label" for="proxy-target">Target URL</label>
        <input
          id="proxy-target"
          v-model="targetUrl"
          type="text"
          class="ru-input ru-mono"
          placeholder="http://127.0.0.1:3000"
          :disabled="busy"
        />
        <span class="ru-site-label">Cache</span>
        <label class="ru-site-check">
          <input v-model="cache" type="checkbox" :disabled="busy" />
          <span>Cache upstream responses for proxied requests</span>
        </label>
      </div>
      <div class="ru-site-actions">
        <button type="button" class="ru-btn ru-btn--secondary" :disabled="busy" @click="showForm = false">
          Cancel
        </button>
        <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="handleSubmit">
          {{ pendingAction === "Add reverse proxy" ? "Saving..." : "Save" }}
        </button>
      </div>
    </div>

    <div v-if="localError && !showForm" class="ru-alert" role="alert">{{ localError }}</div>

    <div class="ru-table-wrap">
      <table class="ru-table ru-site-table">
        <thead>
          <tr>
            <th class="ru-site-checkcol">
              <input
                type="checkbox"
                :checked="allSelected"
                :disabled="proxies.length === 0 || busy"
                aria-label="Select all reverse proxies"
                @change="toggleAll"
              />
            </th>
            <th>Name</th>
            <th>Proxy dir</th>
            <th>Target URL</th>
            <th>Cache</th>
            <th>Status</th>
            <th>Operate</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="proxies.length === 0">
            <td colspan="7" class="ru-site-empty">No reverse proxy rules configured.</td>
          </tr>
          <tr v-for="proxy in proxies" v-else :key="proxy.id">
            <td class="ru-site-checkcol">
              <input
                type="checkbox"
                :checked="selectedIds.has(proxy.id)"
                :disabled="busy"
                :aria-label="`Select ${proxy.name}`"
                @change="toggleRow(proxy.id)"
              />
            </td>
            <td>{{ proxy.name }}</td>
            <td class="ru-mono">{{ proxy.proxy_dir }}</td>
            <td class="ru-mono">{{ proxy.target_url }}</td>
            <td>{{ proxy.cache ? "Yes" : "No" }}</td>
            <td>
              <span
                class="ru-badge"
                :class="proxy.enabled ? 'ru-badge--healthy' : 'ru-badge--warning'"
              >
                <span class="ru-badge__dot" aria-hidden="true" />
                {{ proxy.enabled ? "Enabled" : "Disabled" }}
              </span>
            </td>
            <td>
              <div class="ru-row-actions">
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary ru-site-btn-sm"
                  :disabled="busy"
                  @click="handleToggle(proxy.id, !proxy.enabled)"
                >
                  <Power :size="13" aria-hidden="true" />
                  {{ proxy.enabled ? "Disable" : "Enable" }}
                </button>
                <button
                  type="button"
                  class="ru-btn ru-btn--secondary ru-site-btn-sm"
                  :disabled="busy"
                  @click="handleDelete(proxy.id)"
                >
                  <Trash2 :size="13" aria-hidden="true" /> Delete
                </button>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="ru-site-actions">
      <button
        type="button"
        class="ru-btn ru-btn--secondary"
        :disabled="selectedIds.size === 0 || busy"
        @click="handleDeleteSelected"
      >
        <Trash2 :size="14" aria-hidden="true" />
        Delete Selected{{ selectedIds.size ? ` (${selectedIds.size})` : "" }}
      </button>
    </div>
  </div>
</template>
