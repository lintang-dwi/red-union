<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { RotateCcw, Trash2, X } from "lucide-vue-next";
import { controlPlaneApi } from "@/services/apiClient";
import type { FileRecycleEntry } from "@/types/api";
import { describeFileError, formatBytes, formatTimestamp } from "./fileUtils";

const props = defineProps<{
  nodeId: string;
  token: string;
}>();

const emit = defineEmits<{
  close: [];
  notify: [message: string];
}>();

const entries = ref<FileRecycleEntry[]>([]);
const selected = ref<Set<string>>(new Set());
const loading = ref(true);
const busy = ref(false);
const error = ref<string | null>(null);

const allSelected = computed(
  () => entries.value.length > 0 && entries.value.every((e) => selected.value.has(e.id)),
);

async function load(): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    const res = await controlPlaneApi.listFileRecycleBin(props.token, props.nodeId);
    entries.value = res.entries;
    selected.value = new Set();
  } catch (err) {
    error.value = describeFileError(err, "Failed to load recycle bin.");
  } finally {
    loading.value = false;
  }
}

function toggleAll(): void {
  selected.value = allSelected.value ? new Set() : new Set(entries.value.map((e) => e.id));
}

function toggle(id: string): void {
  const next = new Set(selected.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  selected.value = next;
}

async function restoreSelected(): Promise<void> {
  if (selected.value.size === 0) return;
  busy.value = true;
  error.value = null;
  try {
    await controlPlaneApi.restoreFileRecycleEntries(props.token, props.nodeId, [...selected.value]);
    emit("notify", `Restored ${selected.value.size} item(s) from the Recycle Bin.`);
    await load();
  } catch (err) {
    error.value = describeFileError(err, "Failed to restore items.");
  } finally {
    busy.value = false;
  }
}

async function purgeSelected(): Promise<void> {
  if (selected.value.size === 0) return;
  if (!window.confirm(`Permanently delete ${selected.value.size} recycle bin item(s)? This cannot be undone.`)) {
    return;
  }
  busy.value = true;
  error.value = null;
  try {
    await controlPlaneApi.purgeFileRecycleEntries(props.token, props.nodeId, [...selected.value]);
    emit("notify", `Permanently deleted ${selected.value.size} item(s).`);
    await load();
  } catch (err) {
    error.value = describeFileError(err, "Failed to purge items.");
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
    aria-label="Recycle Bin"
    @click.self="close"
  >
    <div class="ru-files-dialog ru-files-dialog--wide">
      <header class="ru-files-dialog__header">
        <h2 class="ru-files-dialog__title">Recycle Bin</h2>
        <button type="button" class="ru-files-iconbtn" aria-label="Close recycle bin" @click="close">
          <X :size="16" />
        </button>
      </header>

      <div class="ru-files-dialog__body">
        <div v-if="error" class="ru-alert" role="alert">{{ error }}</div>

        <div class="ru-table-wrap">
          <table class="ru-table">
            <thead>
              <tr>
                <th class="ru-files-checkcol">
                  <input
                    type="checkbox"
                    :checked="allSelected"
                    :disabled="entries.length === 0"
                    aria-label="Select all recycle bin items"
                    @change="toggleAll"
                  />
                </th>
                <th>Name</th>
                <th>Original Path</th>
                <th>Deleted At</th>
                <th>Size</th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="loading">
                <td colspan="5"><span class="ru-spinner" aria-hidden="true" /> Loading recycle bin...</td>
              </tr>
              <tr v-else-if="entries.length === 0">
                <td colspan="5">
                  <div class="ru-files-empty">
                    <p class="ru-files-empty__title">Recycle Bin is empty</p>
                    <p class="ru-files-empty__desc">Deleted files appear here until restored or purged.</p>
                  </div>
                </td>
              </tr>
              <tr v-for="item in entries" v-else :key="item.id" :class="{ 'is-selected': selected.has(item.id) }">
                <td class="ru-files-checkcol">
                  <input
                    type="checkbox"
                    :checked="selected.has(item.id)"
                    :aria-label="`Select ${item.name}`"
                    @change="toggle(item.id)"
                  />
                </td>
                <td class="ru-mono">{{ item.name }}</td>
                <td class="ru-mono">{{ item.original_path }}</td>
                <td class="ru-mono">{{ formatTimestamp(item.deleted_at) }}</td>
                <td class="ru-mono">{{ formatBytes(item.size_bytes) }}</td>
              </tr>
            </tbody>
          </table>
        </div>

        <div class="ru-files-inline">
          <button
            type="button"
            class="ru-btn ru-btn--primary"
            :disabled="busy || selected.size === 0"
            @click="restoreSelected"
          >
            <RotateCcw :size="14" aria-hidden="true" /> Restore Selected
          </button>
          <button
            type="button"
            class="ru-btn ru-btn--danger"
            :disabled="busy || selected.size === 0"
            @click="purgeSelected"
          >
            <Trash2 :size="14" aria-hidden="true" /> Empty Selected
          </button>
          <span class="ru-files-field__hint">{{ selected.size }} selected</span>
        </div>
      </div>

      <footer class="ru-files-dialog__footer">
        <button type="button" class="ru-btn ru-btn--secondary" @click="close">Close</button>
      </footer>
    </div>
  </div>
</template>
