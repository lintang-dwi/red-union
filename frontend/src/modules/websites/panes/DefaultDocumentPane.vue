<script setup lang="ts">
import { ref, watch } from "vue";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, saveDefaultDocuments } = useSiteSettingsContext();

const docsInput = ref("");
const localError = ref<string | null>(null);

watch(
  () => settings.value?.default_documents,
  (docs) => {
    docsInput.value = (docs ?? []).join("\n");
  },
  { immediate: true, deep: true },
);

async function handleSave(): Promise<void> {
  localError.value = null;
  const docs = docsInput.value
    .split(/\r?\n/)
    .map((d) => d.trim())
    .filter(Boolean);
  const invalid = docs.find((d) => !/^[A-Za-z0-9._-]+$/.test(d));
  if (invalid) {
    localError.value = `"${invalid}" is not a valid document name. Use plain file names such as index.php.`;
    return;
  }
  await saveDefaultDocuments(docs);
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Default document</h3>

    <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>

    <div class="ru-site-field">
      <label class="ru-site-label" for="default-docs">Default documents</label>
      <textarea
        id="default-docs"
        v-model="docsInput"
        class="ru-input ru-mono ru-site-code"
        rows="8"
        spellcheck="false"
        placeholder="index.php&#10;index.html&#10;index.htm"
        :disabled="busy"
      />
      <p class="ru-site-hint">
        One file name per line. The web server tries them in order when a directory is requested.
      </p>
    </div>

    <div class="ru-site-actions">
      <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="handleSave">
        {{ pendingAction === "Default document" ? "Saving..." : "Save" }}
      </button>
    </div>
  </div>
</template>
