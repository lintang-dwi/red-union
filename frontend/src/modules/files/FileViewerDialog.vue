<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { AlertTriangle, X } from "lucide-vue-next";
import { controlPlaneApi } from "@/services/apiClient";
import type { FileEntry } from "@/types/api";
import { describeFileError, formatBytes } from "./fileUtils";

const props = defineProps<{
  entry: FileEntry;
  nodeId: string;
  token: string;
}>();

const emit = defineEmits<{
  close: [];
  saved: [message: string];
}>();

const content = ref("");
const original = ref("");
const truncated = ref(false);
const isBinary = ref(false);
const sizeBytes = ref<number | null>(null);
const loading = ref(true);
const saving = ref(false);
const error = ref<string | null>(null);

const dirty = computed(() => content.value !== original.value);

async function load(): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    const res = await controlPlaneApi.readFileContent(props.token, props.nodeId, props.entry.path);
    content.value = res.content;
    original.value = res.content;
    truncated.value = res.truncated;
    isBinary.value = res.is_binary;
    sizeBytes.value = res.size_bytes;
  } catch (err) {
    error.value = describeFileError(err, "Failed to read file content.");
  } finally {
    loading.value = false;
  }
}

async function save(): Promise<void> {
  if (saving.value || isBinary.value) return;
  saving.value = true;
  error.value = null;
  try {
    await controlPlaneApi.writeFileContent(props.token, props.nodeId, props.entry.path, content.value);
    original.value = content.value;
    emit("saved", `Saved ${props.entry.path}.`);
  } catch (err) {
    error.value = describeFileError(err, "Failed to save file.");
  } finally {
    saving.value = false;
  }
}

function close(): void {
  emit("close");
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") close();
}

onMounted(() => {
  window.addEventListener("keydown", handleKeydown);
  void load();
});
onBeforeUnmount(() => window.removeEventListener("keydown", handleKeydown));
</script>

<template>
  <div
    class="ru-files-dialog-backdrop"
    role="dialog"
    aria-modal="true"
    :aria-label="`Edit ${entry.name}`"
    @click.self="close"
  >
    <div class="ru-files-dialog ru-files-dialog--wide">
      <header class="ru-files-dialog__header">
        <div>
          <h2 class="ru-files-dialog__title">{{ entry.name }}</h2>
          <div class="ru-files-field__hint ru-mono">{{ entry.path }}</div>
        </div>
        <button type="button" class="ru-files-iconbtn" aria-label="Close editor" @click="close">
          <X :size="16" />
        </button>
      </header>

      <div class="ru-files-dialog__body">
        <div v-if="error" class="ru-alert" role="alert">{{ error }}</div>
        <div v-if="isBinary" class="ru-files-banner" role="status">
          <AlertTriangle :size="15" aria-hidden="true" />
          <span>Binary files cannot be edited in the text viewer. Download the file to inspect it locally.</span>
        </div>
        <div v-else-if="truncated" class="ru-files-banner">
          <AlertTriangle :size="15" aria-hidden="true" />
          <span>
            File is larger than the preview limit ({{ formatBytes(sizeBytes) }}); showing a truncated
            preview. Saving will overwrite the full file.
          </span>
        </div>

        <div v-if="loading" class="ru-files-empty">
          <span class="ru-spinner" aria-hidden="true" /> Loading file content...
        </div>
        <textarea
          v-else
          v-model="content"
          class="ru-files-textarea"
          rows="20"
          spellcheck="false"
          aria-label="File content"
          :disabled="isBinary"
        />
      </div>

      <footer class="ru-files-dialog__footer">
        <button type="button" class="ru-btn ru-btn--secondary" @click="close">Close</button>
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="loading || saving || isBinary || !dirty"
          @click="save"
        >
          {{ saving ? "Saving..." : "Save File" }}
        </button>
      </footer>
    </div>
  </div>
</template>
