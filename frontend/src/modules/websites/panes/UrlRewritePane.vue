<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, saveRewrite, saveRewriteTemplate, notify } =
  useSiteSettingsContext();

const rewriteContent = ref("");
const selectedTemplate = ref("");
const templateName = ref("");
const localError = ref<string | null>(null);
const localNote = ref<string | null>(null);

const templates = computed(() => settings.value?.url_rewrite_templates ?? []);

watch(
  () => settings.value?.url_rewrite,
  (value) => {
    rewriteContent.value = value ?? "";
  },
  { immediate: true },
);

watch(
  () => settings.value?.url_rewrite_template,
  (value) => {
    selectedTemplate.value = value ?? "";
  },
  { immediate: true },
);

async function handleSave(): Promise<void> {
  localError.value = null;
  localNote.value = null;
  await saveRewrite(rewriteContent.value, selectedTemplate.value || undefined);
}

function handleConverter(): void {
  localNote.value =
    "Apache-to-Nginx rewrite conversion is not available in Red Union yet. Write Nginx rewrite rules directly in the editor.";
}

function validateTemplateName(value: string): string | null {
  if (!value) return "Template name is required.";
  if (value.length > 64) return "Template name must be 64 characters or fewer.";
  if (!/^[a-z0-9][a-z0-9._-]*$/.test(value)) {
    return "Template name must start with a lowercase letter or digit and use only lowercase letters, digits, '.', '_' or '-'.";
  }
  return null;
}

async function handleSaveTemplate(): Promise<void> {
  localError.value = null;
  localNote.value = null;
  const name = templateName.value.trim();
  const nameError = validateTemplateName(name);
  if (nameError) {
    localError.value = nameError;
    return;
  }
  const ok = await saveRewriteTemplate(name, rewriteContent.value);
  if (ok) {
    templateName.value = "";
    selectedTemplate.value = name;
  }
}

function handleTemplateChange(): void {
  if (!selectedTemplate.value) return;
  const tpl = templates.value.find((t) => t.name === selectedTemplate.value);
  if (tpl) rewriteContent.value = tpl.content;
  localNote.value = tpl
    ? `Template "${tpl.name}" loaded into the editor. Click Save to apply it to this site.`
    : "";
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">URL rewrite</h3>

    <div class="ru-site-field">
      <label class="ru-site-label" for="rewrite-template">Rewrite template</label>
      <div class="ru-site-inline">
        <select
          id="rewrite-template"
          v-model="selectedTemplate"
          class="ru-select"
          :disabled="busy || templates.length === 0"
          @change="handleTemplateChange"
        >
          <option value="">
            {{ templates.length === 0 ? "No templates available" : "Select template" }}
          </option>
          <option v-for="tpl in templates" :key="tpl.name" :value="tpl.name">
            {{ tpl.name }}
          </option>
        </select>
        <button type="button" class="ru-btn ru-btn--secondary" @click="handleConverter">
          Apache to Nginx converter
        </button>
      </div>
    </div>

    <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>
    <div v-if="localNote" class="ru-alert ru-site-info" role="status">{{ localNote }}</div>

    <div class="ru-site-field">
      <label class="ru-site-label" for="rewrite-editor">Rewrite rules</label>
      <textarea
        id="rewrite-editor"
        v-model="rewriteContent"
        class="ru-input ru-mono ru-site-code"
        rows="14"
        spellcheck="false"
        placeholder="location / {&#10;    try_files $uri $uri/ /index.php?$query_string;&#10;}"
        :disabled="busy"
      />
      <p class="ru-site-hint">
        Nginx rewrite snippet included in the site configuration. Rules are validated and applied by the
        control plane through typed operations.
      </p>
    </div>

    <div class="ru-site-actions">
      <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="handleSave">
        {{ pendingAction === "URL rewrite" ? "Saving..." : "Save" }}
      </button>
      <button
        type="button"
        class="ru-btn ru-btn--secondary"
        :disabled="busy"
        @click="notify('success', 'Rewrite rules reloaded from the last saved settings.')"
      >
        Reload
      </button>
    </div>

    <div class="ru-site-field">
      <label class="ru-site-label" for="rewrite-template-name">Save as template</label>
      <div class="ru-site-inline">
        <input
          id="rewrite-template-name"
          v-model="templateName"
          type="text"
          class="ru-input ru-mono"
          placeholder="laravel"
          :disabled="busy"
        />
        <button
          type="button"
          class="ru-btn ru-btn--secondary"
          :disabled="busy"
          @click="handleSaveTemplate"
        >
          {{ pendingAction && pendingAction.startsWith("Save template") ? "Saving..." : "Save as template" }}
        </button>
      </div>
      <p class="ru-site-hint">
        Template names use lowercase letters, digits, '.', '_' or '-' (max 64 characters). Templates are
        shared across sites and the current editor content is validated against this site's config before
        saving.
      </p>
    </div>
  </div>
</template>
