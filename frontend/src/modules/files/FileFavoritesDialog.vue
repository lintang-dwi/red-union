<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { Star, X } from "lucide-vue-next";
import { controlPlaneApi } from "@/services/apiClient";
import type { FileFavorite } from "@/types/api";
import { describeFileError } from "./fileUtils";

const props = defineProps<{
  nodeId: string;
  token: string;
  currentPath: string;
}>();

const emit = defineEmits<{
  close: [];
  navigate: [path: string];
  notify: [message: string];
}>();

const favorites = ref<FileFavorite[]>([]);
const loading = ref(true);
const busy = ref(false);
const error = ref<string | null>(null);

async function load(): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    const res = await controlPlaneApi.listFileFavorites(props.token, props.nodeId);
    favorites.value = res.favorites;
  } catch (err) {
    error.value = describeFileError(err, "Failed to load favorites.");
  } finally {
    loading.value = false;
  }
}

async function addCurrent(): Promise<void> {
  busy.value = true;
  error.value = null;
  try {
    const res = await controlPlaneApi.addFileFavorite(props.token, props.nodeId, props.currentPath);
    favorites.value = res.favorites;
    emit("notify", `Added ${props.currentPath} to favorites.`);
  } catch (err) {
    error.value = describeFileError(err, "Failed to add favorite.");
  } finally {
    busy.value = false;
  }
}

async function removeFavorite(path: string): Promise<void> {
  busy.value = true;
  error.value = null;
  try {
    await controlPlaneApi.removeFileFavorite(props.token, props.nodeId, path);
    favorites.value = favorites.value.filter((f) => f.path !== path);
    emit("notify", `Removed ${path} from favorites.`);
  } catch (err) {
    error.value = describeFileError(err, "Failed to remove favorite.");
  } finally {
    busy.value = false;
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
    aria-label="Favorite List"
    @click.self="close"
  >
    <div class="ru-files-dialog ru-files-dialog--wide">
      <header class="ru-files-dialog__header">
        <h2 class="ru-files-dialog__title">Favorite List</h2>
        <button type="button" class="ru-files-iconbtn" aria-label="Close favorites" @click="close">
          <X :size="16" />
        </button>
      </header>

      <div class="ru-files-dialog__body">
        <div v-if="error" class="ru-alert" role="alert">{{ error }}</div>
        <div class="ru-files-inline">
          <span class="ru-files-field__hint">
            Current directory: <code class="ru-mono">{{ currentPath }}</code>
          </span>
          <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="addCurrent">
            <Star :size="14" aria-hidden="true" /> Add Current Directory
          </button>
        </div>

        <div class="ru-table-wrap">
          <table class="ru-table">
            <thead>
              <tr>
                <th>Path</th>
                <th>Operate</th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="loading">
                <td colspan="2"><span class="ru-spinner" aria-hidden="true" /> Loading favorites...</td>
              </tr>
              <tr v-else-if="favorites.length === 0">
                <td colspan="2">
                  <div class="ru-files-empty">
                    <p class="ru-files-empty__title">No Data</p>
                    <p class="ru-files-empty__desc">Add the current directory to access it quickly later.</p>
                  </div>
                </td>
              </tr>
              <tr v-for="fav in favorites" v-else :key="fav.path">
                <td class="ru-mono">{{ fav.path }}</td>
                <td>
                  <div class="ru-files-inline">
                    <button
                      type="button"
                      class="ru-btn ru-btn--secondary"
                      @click="emit('navigate', fav.path)"
                    >
                      Open
                    </button>
                    <button
                      type="button"
                      class="ru-btn ru-btn--secondary"
                      :disabled="busy"
                      @click="removeFavorite(fav.path)"
                    >
                      Remove
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>

      <footer class="ru-files-dialog__footer">
        <button type="button" class="ru-btn ru-btn--secondary" @click="close">Close</button>
      </footer>
    </div>
  </div>
</template>
