<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Terminal } from "lucide-vue-next";
import { useSiteSettingsContext } from "../useSiteSettings";

const { site, settings, busy, pendingAction, installComposer } = useSiteSettingsContext();

const noDev = ref(true);

watch(
  () => settings.value?.composer.no_dev,
  (value) => {
    if (typeof value === "boolean") noDev.value = value;
  },
  { immediate: true },
);

const composer = computed(() => settings.value?.composer ?? null);
const supportsExecute = computed(() => composer.value?.supports_execute !== false);

const previewCommand = computed(
  () => `composer install --no-interaction${noDev.value ? " --no-dev" : ""}`,
);

async function handleExecute(): Promise<void> {
  if (!supportsExecute.value) return;
  await installComposer(noDev.value);
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Composer</h3>

    <div class="ru-site-form-grid">
      <label class="ru-site-label" for="composer-version">PHP</label>
      <input
        id="composer-version"
        type="text"
        class="ru-input ru-mono"
        :value="composer?.php_version ? `PHP-${composer.php_version}` : 'No PHP assigned to this site'"
        readonly
      />

      <label class="ru-site-label" for="composer-source">Source</label>
      <select id="composer-source" class="ru-select" disabled>
        <option value="packagist">Official (packagist.org)</option>
      </select>

      <label class="ru-site-label" for="composer-user">User</label>
      <input id="composer-user" type="text" class="ru-input ru-mono" :value="site.linux_user" readonly />

      <label class="ru-site-label" for="composer-dir">Dir</label>
      <input
        id="composer-dir"
        type="text"
        class="ru-input ru-mono"
        :value="composer?.document_root ?? settings?.directory.effective_document_root ?? site.document_root"
        readonly
      />

      <span class="ru-site-label">Options</span>
      <label class="ru-site-check">
        <input v-model="noDev" type="checkbox" :disabled="busy || !supportsExecute" />
        <span>Skip dev dependencies (--no-dev)</span>
      </label>
    </div>

    <p v-if="composer?.note" class="ru-site-hint" role="status">{{ composer.note }}</p>

    <div class="ru-site-preview" aria-live="polite">
      <Terminal :size="14" aria-hidden="true" />
      <span class="ru-mono">{{ previewCommand }}</span>
    </div>

    <div class="ru-site-actions">
      <button
        type="button"
        class="ru-btn ru-btn--primary"
        :disabled="busy || !supportsExecute"
        @click="handleExecute"
      >
        {{ pendingAction === "Composer install" ? "Installing..." : "Execute" }}
      </button>
    </div>

    <p class="ru-site-hint">
      Only the allowlisted <code class="ru-mono">composer install --no-interaction [--no-dev]</code>
      command is supported. It runs as <code class="ru-mono">{{ site.linux_user }}</code> in the site's
      document root through the restricted backend executor. Composer require, extra parameters, and
      custom working directories are not available yet.
    </p>
  </div>
</template>
