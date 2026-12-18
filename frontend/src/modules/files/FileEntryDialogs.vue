<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { AlertTriangle, X } from "lucide-vue-next";
import type { FileDialogRequest, FileFormPayload } from "./fileUtils";
import { validateEntryName, validateMode } from "./fileUtils";

const props = defineProps<{
  dialog: FileDialogRequest;
  currentPath: string;
  busy: boolean;
  error: string | null;
}>();

const emit = defineEmits<{
  close: [];
  submit: [payload: FileFormPayload];
}>();

const name = ref("");
const mode = ref("755");
const protect = ref(false);
const targetDir = ref("");
const permanent = ref(false);
const remoteUrl = ref("https://");
const remoteFilename = ref("");
const localError = ref<string | null>(null);
const firstInput = ref<HTMLInputElement | null>(null);

const kind = computed(() => props.dialog.kind);
const entry = computed(() => props.dialog.entry ?? null);
const paths = computed(() => props.dialog.paths ?? (entry.value ? [entry.value.path] : []));

const title = computed(() => {
  switch (kind.value) {
    case "new-dir":
      return "New Directory";
    case "new-file":
      return "New Blank File";
    case "rename":
      return `Rename — ${entry.value?.name ?? ""}`;
    case "permissions":
      return `Permissions — ${entry.value?.name ?? ""}`;
    case "copy":
      return entry.value ? `Copy — ${entry.value.name}` : `Copy ${paths.value.length} item(s)`;
    case "move":
      return entry.value ? `Move — ${entry.value.name}` : `Move ${paths.value.length} item(s)`;
    case "delete":
      return `Delete ${paths.value.length} item(s)`;
    case "remote-download":
      return "Download File";
    case "backup":
      return "Backup PMSN";
    default:
      return "File operation";
  }
});

const itemSummary = computed(() => paths.value.map((p) => p.split("/").filter(Boolean).pop() ?? p));

function reset(): void {
  localError.value = null;
  const current = props.dialog;
  name.value =
    current.kind === "rename" || current.kind === "new-dir" || current.kind === "new-file"
      ? (current.entry?.name ?? "")
      : "";
  if (current.kind === "new-dir" || current.kind === "new-file") name.value = "";
  mode.value = current.entry?.mode ?? "755";
  protect.value = current.entry?.protected ?? false;
  targetDir.value = props.currentPath;
  permanent.value = false;
  remoteUrl.value = "https://";
  remoteFilename.value = "";
  void nextTick(() => {
    firstInput.value?.focus();
    firstInput.value?.select?.();
  });
}

watch(() => props.dialog, reset, { immediate: true });

function close(): void {
  if (props.busy) return;
  emit("close");
}

function submit(): void {
  localError.value = null;
  const trimmedName = name.value.trim();

  if (kind.value === "new-dir" || kind.value === "new-file") {
    const err = validateEntryName(trimmedName);
    if (err) {
      localError.value = err;
      return;
    }
    emit("submit", { kind: kind.value, name: trimmedName });
    return;
  }
  if (kind.value === "rename") {
    const err = validateEntryName(trimmedName);
    if (err) {
      localError.value = err;
      return;
    }
    if (trimmedName === entry.value?.name) {
      localError.value = "Enter a different name to rename.";
      return;
    }
    emit("submit", { kind: "rename", name: trimmedName });
    return;
  }
  if (kind.value === "permissions") {
    const err = validateMode(mode.value);
    if (err) {
      localError.value = err;
      return;
    }
    emit("submit", { kind: "permissions", mode: mode.value.trim(), protect: protect.value });
    return;
  }
  if (kind.value === "copy" || kind.value === "move") {
    const dir = targetDir.value.trim();
    if (!dir.startsWith("/")) {
      localError.value = "Target directory must be an absolute path starting with '/'.";
      return;
    }
    emit("submit", { kind: kind.value, targetDir: dir });
    return;
  }
  if (kind.value === "delete") {
    emit("submit", { kind: "delete", permanent: permanent.value });
    return;
  }
  if (kind.value === "remote-download") {
    const url = remoteUrl.value.trim();
    if (!/^https?:\/\/.+/i.test(url)) {
      localError.value = "Enter a valid http:// or https:// URL.";
      return;
    }
    const dir = targetDir.value.trim();
    if (!dir.startsWith("/")) {
      localError.value = "Download directory must be an absolute path starting with '/'.";
      return;
    }
    emit("submit", {
      kind: "remote-download",
      url,
      targetDir: dir,
      filename: remoteFilename.value.trim(),
    });
    return;
  }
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
    :aria-label="title"
    @click.self="close"
  >
    <form class="ru-files-dialog" @submit.prevent="submit">
      <header class="ru-files-dialog__header">
        <h2 class="ru-files-dialog__title">{{ title }}</h2>
        <button type="button" class="ru-files-iconbtn" aria-label="Close dialog" @click="close">
          <X :size="16" />
        </button>
      </header>

      <div class="ru-files-dialog__body">
        <div v-if="localError || error" class="ru-alert" role="alert">
          {{ localError || error }}
        </div>

        <template v-if="kind === 'new-dir' || kind === 'new-file'">
          <label class="ru-files-field">
            <span class="ru-files-field__label">
              {{ kind === "new-dir" ? "Directory name" : "File name" }}
            </span>
            <input
              ref="firstInput"
              v-model="name"
              type="text"
              class="ru-files-input"
              :placeholder="kind === 'new-dir' ? 'e.g. assets' : 'e.g. index.html'"
            />
            <span class="ru-files-field__hint">Location: <code class="ru-mono">{{ currentPath }}</code></span>
          </label>
        </template>

        <template v-else-if="kind === 'rename'">
          <label class="ru-files-field">
            <span class="ru-files-field__label">New name</span>
            <input ref="firstInput" v-model="name" type="text" class="ru-files-input" />
            <span class="ru-files-field__hint">Path: <code class="ru-mono">{{ entry?.path }}</code></span>
          </label>
        </template>

        <template v-else-if="kind === 'permissions'">
          <label class="ru-files-field">
            <span class="ru-files-field__label">Permission mode (octal)</span>
            <input
              ref="firstInput"
              v-model="mode"
              type="text"
              class="ru-files-input ru-mono"
              placeholder="755"
              maxlength="4"
            />
            <span class="ru-files-field__hint">Examples: 755 for directories, 644 for files.</span>
          </label>
          <label class="ru-files-check">
            <input v-model="protect" type="checkbox" />
            <span>Protected (write-protected / locked)</span>
          </label>
        </template>

        <template v-else-if="kind === 'copy' || kind === 'move'">
          <div class="ru-files-field">
            <span class="ru-files-field__label">Items</span>
            <code class="ru-mono">{{ itemSummary.join(", ") }}</code>
          </div>
          <label class="ru-files-field">
            <span class="ru-files-field__label">Target directory</span>
            <input
              ref="firstInput"
              v-model="targetDir"
              type="text"
              class="ru-files-input ru-mono"
              placeholder="/www/wwwroot"
            />
            <span class="ru-files-field__hint">Absolute path on the target node.</span>
          </label>
        </template>

        <template v-else-if="kind === 'delete'">
          <p class="ru-files-field__hint">
            Delete the following {{ paths.length }} item(s)? By default items are moved to the
            Recycle Bin so they can be restored.
          </p>
          <div class="ru-files-result-list">
            <div v-for="item in itemSummary" :key="item" class="ru-files-result-row">
              <span class="ru-files-result-row__path">{{ item }}</span>
            </div>
          </div>
          <label class="ru-files-check">
            <input v-model="permanent" type="checkbox" />
            <span>Permanently delete (skip Recycle Bin)</span>
          </label>
        </template>

        <template v-else-if="kind === 'remote-download'">
          <label class="ru-files-field">
            <span class="ru-files-field__label">URL Address</span>
            <input ref="firstInput" v-model="remoteUrl" type="url" class="ru-files-input" placeholder="https://" />
          </label>
          <label class="ru-files-field">
            <span class="ru-files-field__label">Download To</span>
            <input v-model="targetDir" type="text" class="ru-files-input ru-mono" />
          </label>
          <label class="ru-files-field">
            <span class="ru-files-field__label">File Name</span>
            <input v-model="remoteFilename" type="text" class="ru-files-input" placeholder="Please Input (optional)" />
          </label>
        </template>

        <template v-else-if="kind === 'backup'">
          <div class="ru-files-banner">
            <AlertTriangle :size="15" aria-hidden="true" />
            <span>Backup PMSN is not available in Red Union.</span>
          </div>
          <p class="ru-files-field__hint">
            Red Union does not provide aaPanel's PMSN cloud backup. Use the site
            <strong>Backup</strong> action on the Websites page (Hosting Ops) instead.
          </p>
        </template>
      </div>

      <footer class="ru-files-dialog__footer">
        <button type="button" class="ru-btn ru-btn--secondary" @click="close">
          {{ kind === "backup" ? "Close" : "Cancel" }}
        </button>
        <button
          v-if="kind !== 'backup'"
          type="submit"
          class="ru-btn ru-btn--primary"
          :disabled="busy"
          :class="{ 'ru-btn--danger': kind === 'delete' }"
        >
          {{ busy ? "Working..." : kind === "delete" ? "Delete" : "Confirm" }}
        </button>
      </footer>
    </form>
  </div>
</template>
