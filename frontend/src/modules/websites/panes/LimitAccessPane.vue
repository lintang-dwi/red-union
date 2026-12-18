<script setup lang="ts">
import { computed, ref } from "vue";
import { Trash2 } from "lucide-vue-next";
import type { SiteLimitAccessRequest } from "@/types/api";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, pendingAction, addLimitAccess, removeLimitAccess } = useSiteSettingsContext();

const nameInput = ref("");
const pathInput = ref("");
const userInput = ref("");
const passwordInput = ref("");
const localError = ref<string | null>(null);

const entries = computed(() => settings.value?.limit_access ?? []);

async function handleAdd(): Promise<void> {
  localError.value = null;
  const name = nameInput.value.trim();
  const path = pathInput.value.trim();
  const user = userInput.value.trim();
  if (!name) {
    localError.value = "Name is required.";
    return;
  }
  if (!path.startsWith("/") || path.split("/").includes("..") || /\s/.test(path)) {
    localError.value = "Path must be an absolute path starting with '/' and without '..'.";
    return;
  }
  if (!user) {
    localError.value = "Username is required for basic authentication.";
    return;
  }
  if (!/^[A-Za-z0-9._-]{1,64}$/.test(user)) {
    localError.value = "Username may only contain letters, digits, dot, underscore and hyphen (max 64).";
    return;
  }
  if (passwordInput.value.length < 4 || passwordInput.value.length > 128) {
    localError.value = "Password must be between 4 and 128 characters.";
    return;
  }
  const payload: SiteLimitAccessRequest = {
    name,
    path,
    auth_user: user,
    password: passwordInput.value,
  };
  const ok = await addLimitAccess(payload);
  if (ok) {
    nameInput.value = "";
    pathInput.value = "";
    userInput.value = "";
    passwordInput.value = "";
  }
}

async function handleDelete(id: string): Promise<void> {
  localError.value = null;
  await removeLimitAccess(id);
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Limit access</h3>

    <p class="ru-site-hint">
      Protect a path with an HTTP basic authentication user and password. Deny access and traffic control
      rules are not available on the backend yet.
    </p>

    <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>

    <div class="ru-table-wrap">
      <table class="ru-table ru-site-table">
        <thead>
          <tr>
            <th>Name</th>
            <th>Path</th>
            <th>User</th>
            <th>Operate</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="entries.length === 0">
            <td colspan="4" class="ru-site-empty">No Data</td>
          </tr>
          <tr v-for="entry in entries" v-else :key="entry.id">
            <td>{{ entry.name }}</td>
            <td class="ru-mono">{{ entry.path }}</td>
            <td class="ru-mono">{{ entry.auth_user || "-" }}</td>
            <td>
              <button
                type="button"
                class="ru-btn ru-btn--secondary ru-site-btn-sm"
                :disabled="pendingAction !== null"
                @click="handleDelete(entry.id)"
              >
                <Trash2 :size="13" aria-hidden="true" /> Delete
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="ru-site-form-grid">
      <label class="ru-site-label" for="limit-name">Name</label>
      <input
        id="limit-name"
        v-model="nameInput"
        type="text"
        class="ru-input"
        placeholder="Rule name"
        :disabled="pendingAction !== null"
      />
      <label class="ru-site-label" for="limit-path">Path</label>
      <input
        id="limit-path"
        v-model="pathInput"
        type="text"
        class="ru-input ru-mono"
        placeholder="/admin"
        :disabled="pendingAction !== null"
      />
      <label class="ru-site-label" for="limit-user">Username</label>
      <input
        id="limit-user"
        v-model="userInput"
        type="text"
        class="ru-input"
        autocomplete="off"
        placeholder="admin"
        :disabled="pendingAction !== null"
      />
      <label class="ru-site-label" for="limit-password">Password</label>
      <input
        id="limit-password"
        v-model="passwordInput"
        type="password"
        class="ru-input"
        autocomplete="new-password"
        placeholder="Password (4-128 characters)"
        :disabled="pendingAction !== null"
      />
    </div>

    <div class="ru-site-actions">
      <button
        type="button"
        class="ru-btn ru-btn--primary"
        :disabled="pendingAction !== null"
        @click="handleAdd"
      >
        Add limit access
      </button>
    </div>
  </div>
</template>
