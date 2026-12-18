<script setup lang="ts">
import { computed, ref } from "vue";
import { Plus, Trash2 } from "lucide-vue-next";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, addRedirect, removeRedirect } = useSiteSettingsContext();

const formKind = ref<"domain" | "404" | null>(null);
const source = ref("");
const target = ref("");
const status = ref<301 | 302>(301);
const localError = ref<string | null>(null);
const bulkAction = ref("");

const redirects = computed(() => settings.value?.redirects ?? []);

function openForm(kind: "domain" | "404"): void {
  formKind.value = kind;
  source.value = "";
  target.value = "";
  status.value = 301;
  localError.value = null;
}

function closeForm(): void {
  formKind.value = null;
  localError.value = null;
}

function validateTarget(value: string): string | null {
  if (!value) return "Redirected To is required.";
  if (/^https?:\/\/[^\s]+$/i.test(value)) return null;
  if (value.startsWith("/") && !value.includes("..")) return null;
  return "Target must be an http(s):// URL or an absolute path starting with '/'.";
}

function validateSource(value: string): string | null {
  if (!value.startsWith("/")) return "Redirected source must be an absolute path starting with '/'.";
  if (value.includes("..")) return "Redirected source cannot contain '..' segments.";
  if (/[\s\u0000-\u001f]/.test(value)) return "Redirected source cannot contain spaces or control characters.";
  return null;
}

async function handleSubmit(): Promise<void> {
  localError.value = null;
  if (!formKind.value) return;
  const src = source.value.trim();
  const dst = target.value.trim();
  if (formKind.value === "domain") {
    const sourceError = validateSource(src);
    if (sourceError) {
      localError.value = sourceError;
      return;
    }
  }
  const targetError = validateTarget(dst);
  if (targetError) {
    localError.value = targetError;
    return;
  }
  const ok = await addRedirect({
    source: formKind.value === "404" ? "404" : src,
    target: dst,
    kind: formKind.value,
    status: formKind.value === "404" ? 404 : status.value,
  });
  if (ok) closeForm();
}

async function handleDelete(id: string): Promise<void> {
  localError.value = null;
  await removeRedirect(id);
}

async function handleBulkExecute(): Promise<void> {
  localError.value = null;
  if (bulkAction.value !== "delete-all") {
    localError.value = "Choose an action to execute.";
    return;
  }
  if (redirects.value.length === 0) {
    localError.value = "There are no redirects to delete.";
    return;
  }
  if (!window.confirm(`Delete all ${redirects.value.length} redirect rule(s)?`)) return;
  for (const rule of [...redirects.value]) {
    const ok = await removeRedirect(rule.id);
    if (!ok) break;
  }
  bulkAction.value = "";
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Redirect</h3>

    <div class="ru-site-actions">
      <button
        type="button"
        class="ru-btn ru-btn--primary"
        :disabled="busy"
        :aria-expanded="formKind === 'domain'"
        @click="openForm('domain')"
      >
        <Plus :size="14" aria-hidden="true" /> Add redirect
      </button>
      <button
        type="button"
        class="ru-btn ru-btn--secondary"
        :disabled="busy"
        :aria-expanded="formKind === '404'"
        @click="openForm('404')"
      >
        <Plus :size="14" aria-hidden="true" /> 404 Redirect
      </button>
    </div>

    <div v-if="formKind" class="ru-site-card ru-site-form-card">
      <div class="ru-site-card__title">
        {{ formKind === "domain" ? "Add redirect" : "Add 404 redirect" }}
      </div>
      <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>
      <div class="ru-site-form-grid">
        <template v-if="formKind === 'domain'">
          <label class="ru-site-label" for="redirect-source">Redirected</label>
          <input
            id="redirect-source"
            v-model="source"
            type="text"
            class="ru-input ru-mono"
            placeholder="/old-path"
            :disabled="busy"
          />
        </template>
        <label class="ru-site-label" for="redirect-target">Redirected To</label>
        <input
          id="redirect-target"
          v-model="target"
          type="text"
          class="ru-input ru-mono"
          placeholder="https://new.example.com or /index.html"
          :disabled="busy"
        />
        <template v-if="formKind === 'domain'">
          <label class="ru-site-label" for="redirect-status">Status</label>
          <select id="redirect-status" v-model.number="status" class="ru-select" :disabled="busy">
            <option :value="301">301 Permanent</option>
            <option :value="302">302 Temporary</option>
          </select>
        </template>
      </div>
      <div class="ru-site-actions">
        <button type="button" class="ru-btn ru-btn--secondary" :disabled="busy" @click="closeForm">
          Cancel
        </button>
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="busy"
          @click="handleSubmit"
        >
          {{ pendingAction === "Add redirect" ? "Saving..." : "Save" }}
        </button>
      </div>
    </div>

    <div v-if="localError && !formKind" class="ru-alert" role="alert">{{ localError }}</div>

    <div class="ru-table-wrap">
      <table class="ru-table ru-site-table">
        <thead>
          <tr>
            <th>Redirected</th>
            <th>Type</th>
            <th>Redirected To</th>
            <th>Status</th>
            <th>Operate</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="redirects.length === 0">
            <td colspan="5" class="ru-site-empty">No redirect rules configured.</td>
          </tr>
          <tr v-for="rule in redirects" v-else :key="rule.id">
            <td class="ru-mono">{{ rule.source }}</td>
            <td>{{ rule.kind === "domain" ? "Domain" : "404" }}</td>
            <td class="ru-mono">{{ rule.target }}</td>
            <td>
              <span class="ru-mono">{{ rule.status }}</span>
              <span v-if="!rule.enabled" class="ru-badge ru-site-badge">Disabled</span>
            </td>
            <td>
              <button
                type="button"
                class="ru-btn ru-btn--secondary ru-site-btn-sm"
                :disabled="busy"
                @click="handleDelete(rule.id)"
              >
                <Trash2 :size="13" aria-hidden="true" /> Delete
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="ru-site-bulkbar">
      <select v-model="bulkAction" class="ru-select" aria-label="Bulk redirect action" :disabled="busy">
        <option value="">Select action</option>
        <option value="delete-all">Delete all redirects</option>
      </select>
      <button
        type="button"
        class="ru-btn ru-btn--secondary"
        :disabled="busy || !bulkAction"
        @click="handleBulkExecute"
      >
        Execute
      </button>
    </div>
  </div>
</template>
