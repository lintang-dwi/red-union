<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { X } from "lucide-vue-next";
import { controlPlaneApi } from "@/services/apiClient";
import type { FileSearchMatch } from "@/types/api";
import { describeFileError } from "./fileUtils";

const props = defineProps<{
  nodeId: string;
  token: string;
  currentPath: string;
}>();

const emit = defineEmits<{
  close: [];
  "open-file": [path: string];
}>();

const query = ref("");
const directory = ref(props.currentPath);
const includeSubdir = ref(true);
const suffixes = ref("");
const searching = ref(false);
const searched = ref(false);
const error = ref<string | null>(null);
const results = ref<FileSearchMatch[]>([]);

async function runSearch(): Promise<void> {
  const q = query.value.trim();
  const dir = directory.value.trim();
  if (!q) {
    error.value = "Please enter search content.";
    return;
  }
  if (!dir.startsWith("/")) {
    error.value = "Directory must be an absolute path starting with '/'.";
    return;
  }
  searching.value = true;
  searched.value = true;
  error.value = null;
  try {
    const res = await controlPlaneApi.searchFileContent(props.token, {
      node_id: props.nodeId,
      path: dir,
      query: q,
      include_subdirs: includeSubdir.value,
      suffixes: suffixes.value.trim() || undefined,
    });
    results.value = res.matches;
  } catch (err) {
    results.value = [];
    error.value = describeFileError(err, "Failed to search file content.");
  } finally {
    searching.value = false;
  }
}

function close(): void {
  emit("close");
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") close();
}

onMounted(() => window.addEventListener("keydown", handleKeydown));
onBeforeUnmount(() => window.removeEventListener("keydown", handleKeydown));
</script>

<template>
  <div
    class="ru-files-dialog-backdrop"
    role="dialog"
    aria-modal="true"
    aria-label="Search File Content"
    @click.self="close"
  >
    <div class="ru-files-dialog ru-files-dialog--wide">
      <header class="ru-files-dialog__header">
        <h2 class="ru-files-dialog__title">Search File Content</h2>
        <button type="button" class="ru-files-iconbtn" aria-label="Close search" @click="close">
          <X :size="16" />
        </button>
      </header>

      <form class="ru-files-dialog__body" @submit.prevent="runSearch">
        <div v-if="error" class="ru-alert" role="alert">{{ error }}</div>

        <div class="ru-files-inline">
          <span class="ru-files-field__label">Search content</span>
          <select class="ru-files-input" aria-label="Search type">
            <option value="file">File</option>
          </select>
          <input
            v-model="query"
            type="text"
            class="ru-files-input"
            style="flex: 1"
            placeholder="Please enter search content"
            aria-label="Search content"
          />
          <button type="submit" class="ru-btn ru-btn--primary" :disabled="searching">
            {{ searching ? "Searching..." : "Search" }}
          </button>
        </div>

        <div class="ru-files-inline">
          <span class="ru-files-field__label">Directory</span>
          <input
            v-model="directory"
            type="text"
            class="ru-files-input ru-mono"
            style="flex: 1; min-width: 180px"
            aria-label="Search directory"
          />
          <label class="ru-files-check">
            <input v-model="includeSubdir" type="checkbox" />
            <span>Include subdir</span>
          </label>
        </div>

        <div class="ru-files-inline">
          <span class="ru-files-field__label">File suffix</span>
          <input
            v-model="suffixes"
            type="text"
            class="ru-files-input"
            style="flex: 1; min-width: 180px"
            placeholder="Select or enter suffix types, separated by commas"
            aria-label="File suffix"
          />
        </div>

        <div class="ru-files-result-list" style="min-height: 220px; max-height: 320px">
          <div v-if="!searched && !searching" class="ru-files-empty">
            <p class="ru-files-empty__title">Enter search content to search in files</p>
            <p class="ru-files-empty__desc">Detailed options can effectively shorten search time</p>
          </div>
          <div v-else-if="searching" class="ru-files-empty">
            <span class="ru-spinner" aria-hidden="true" /> Searching...
          </div>
          <div v-else-if="results.length === 0" class="ru-files-empty">
            <p class="ru-files-empty__title">No matches found</p>
            <p class="ru-files-empty__desc">Try a different keyword or directory.</p>
          </div>
          <button
            v-for="match in results"
            :key="`${match.path}:${match.line_number ?? 0}`"
            type="button"
            class="ru-files-result-row"
            @click="emit('open-file', match.path)"
          >
            <span class="ru-files-result-row__path">
              {{ match.path }}<template v-if="match.line_number">:{{ match.line_number }}</template>
            </span>
            <span v-if="match.preview" class="ru-files-result-row__preview">{{ match.preview }}</span>
          </button>
        </div>

        <ul class="ru-files-helplist">
          <li>Content search reads text files inside the allowed root directories only.</li>
          <li>The backend returns at most 200 matches; file suffix filtering is applied client-side to those matches.</li>
        </ul>
      </form>
    </div>
  </div>
</template>
