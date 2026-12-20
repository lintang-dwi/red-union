<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  ArrowLeft,
  ChevronDown,
  ChevronRight,
  CloudDownload,
  Copy,
  Download,
  Eye,
  FilePlus,
  FileText,
  Folder,
  FolderPlus,
  Lock,
  LockOpen,
  Move,
  Pencil,
  RefreshCw,
  Search,
  Settings,
  Star,
  Trash2,
  Upload,
} from "lucide-vue-next";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import type { FileEntry } from "@/types/api";
import FileEntryDialogs from "./FileEntryDialogs.vue";
import FileFavoritesDialog from "./FileFavoritesDialog.vue";
import FileRecycleBinDialog from "./FileRecycleBinDialog.vue";
import FileSearchDialog from "./FileSearchDialog.vue";
import FileViewerDialog from "./FileViewerDialog.vue";
import {
  describeFileError,
  formatBytes,
  formatTimestamp,
  joinRemotePath,
  splitPathSegments,
  type FileDialogKind,
  type FileDialogRequest,
  type FileFormPayload,
} from "./fileUtils";
import "./files.css";

const fleet = useFleetStore();

const roots = ref<Array<{ id: string; label: string; path: string; writable?: boolean }>>([]);
const currentRootId = ref("");
const currentPath = ref("");
const parentPath = ref<string | null>(null);
const entries = ref<FileEntry[]>([]);
const totalDirs = ref(0);
const totalFiles = ref(0);
const totalSizeBytes = ref<number | null>(null);
const loading = ref(false);
const uploading = ref(false);
const errorMsg = ref<string | null>(null);
const feedback = ref<string | null>(null);

const searchQuery = ref("");
const activeSearch = ref("");
const includeSubdir = ref(false);

const selected = ref<Set<string>>(new Set());
const page = ref(1);
const perPage = ref(100);
const gotoPage = ref<string>("1");

const dirSizes = ref<Record<string, string>>({});
const dirSizeLoading = ref<Record<string, boolean>>({});

type MenuId = "new" | "favorite" | "operations";
const openMenu = ref<MenuId | null>(null);

const dialog = ref<FileDialogRequest | null>(null);
const dialogBusy = ref(false);
const dialogError = ref<string | null>(null);
const uploadInput = ref<HTMLInputElement | null>(null);

const FORM_DIALOG_KINDS: FileDialogKind[] = [
  "new-dir",
  "new-file",
  "rename",
  "permissions",
  "copy",
  "move",
  "delete",
  "remote-download",
  "backup",
];

const currentRoot = computed(() => roots.value.find((r) => r.id === currentRootId.value) ?? null);
const hasSystemRoot = computed(() => roots.value.some((r) => r.path === "/"));
const crumbs = computed(() => splitPathSegments(currentPath.value));
const canGoUp = computed(() => {
  if (!currentPath.value) return false;
  if (hasSystemRoot.value) return currentPath.value !== "/";
  return Boolean(currentRoot.value) && currentPath.value !== currentRoot.value?.path;
});
const totalEntries = computed(() => entries.value.length);
const totalPages = computed(() => Math.max(1, Math.ceil(totalEntries.value / perPage.value)));
const pagedEntries = computed(() =>
  entries.value.slice((page.value - 1) * perPage.value, page.value * perPage.value),
);
const pageNumbers = computed(() => {
  const start = Math.max(1, Math.min(page.value - 2, totalPages.value - 4));
  const end = Math.min(totalPages.value, start + 4);
  const nums: number[] = [];
  for (let i = start; i <= end; i += 1) nums.push(i);
  return nums;
});
const selectedList = computed(() =>
  entries.value.filter((e) => selected.value.has(e.path)).map((e) => e.path),
);
const selectedCount = computed(() => selectedList.value.length);
const allSelected = computed(
  () => pagedEntries.value.length > 0 && pagedEntries.value.every((e) => selected.value.has(e.path)),
);
const someSelected = computed(
  () =>
    pagedEntries.value.some((e) => selected.value.has(e.path)) &&
    !allSelected.value,
);
const formDialog = computed(() =>
  dialog.value && FORM_DIALOG_KINDS.includes(dialog.value.kind) ? dialog.value : null,
);
const totalSizeLabel = computed(() =>
  totalSizeBytes.value !== null ? formatBytes(totalSizeBytes.value) : "Calculate",
);
const emptyState = computed(() => {
  if (errorMsg.value && entries.value.length === 0) {
    return { title: "Unable to load directory", desc: errorMsg.value };
  }
  if (activeSearch.value) {
    return {
      title: `No files matching "${activeSearch.value}"`,
      desc: "Try a broader search term or enable Include subdir.",
    };
  }
  return { title: "This directory is empty", desc: "Use New to create a file or directory." };
});

function nodeContext(): { token: string; nodeId: string } | null {
  const token = fleet.authToken;
  const nodeId = fleet.targetNodeForAction?.id;
  if (!token) {
    errorMsg.value = "Sign in as Operator or Admin in Settings to manage files.";
    return null;
  }
  if (!nodeId) {
    errorMsg.value = "No target node available.";
    return null;
  }
  return { token, nodeId };
}

async function loadDirectory(): Promise<void> {
  const ctx = nodeContext();
  if (!ctx) return;
  if (!currentPath.value) return;
  loading.value = true;
  errorMsg.value = null;
  try {
    const res = await controlPlaneApi.listFiles(ctx.token, {
      node_id: ctx.nodeId,
      path: currentPath.value,
      search: activeSearch.value || undefined,
      include_subdirs: includeSubdir.value || undefined,
    });
    entries.value = res.entries;
    parentPath.value = res.parent_path;
    currentPath.value = res.path || currentPath.value;
    syncMatchingRoot(currentPath.value);
    totalDirs.value = res.total_directories;
    totalFiles.value = res.total_files;
    totalSizeBytes.value = res.total_size_bytes;
    selected.value = new Set();
    page.value = 1;
    gotoPage.value = "1";
  } catch (err) {
    entries.value = [];
    errorMsg.value = describeFileError(err, "Failed to list directory.");
  } finally {
    loading.value = false;
  }
}

async function initialize(): Promise<void> {
  const ctx = nodeContext();
  if (!ctx) return;
  loading.value = true;
  errorMsg.value = null;
  try {
    const res = await controlPlaneApi.listFileRoots(ctx.token, ctx.nodeId);
    roots.value = res.roots;
    if (roots.value.length === 0) {
      currentRootId.value = "";
      entries.value = [];
      errorMsg.value = "No allowed root directories are configured for this node.";
      return;
    }
    const root = roots.value.find((r) => r.id === currentRootId.value) ?? roots.value[0];
    currentRootId.value = root.id;
    currentPath.value = root.path;
    activeSearch.value = "";
    await loadDirectory();
  } catch (err) {
    roots.value = [];
    entries.value = [];
    errorMsg.value = describeFileError(err, "Failed to load file manager roots.");
  } finally {
    loading.value = false;
  }
}

function syncMatchingRoot(path: string): void {
  const clean = path === "/" ? "/" : path.replace(/\/+$/, "");
  let bestId = "";
  let bestLen = -1;
  for (const r of roots.value) {
    const rClean = r.path === "/" ? "/" : r.path.replace(/\/+$/, "");
    const matches =
      rClean === "/"
        ? clean.startsWith("/")
        : clean === rClean || clean.startsWith(`${rClean}/`);
    if (matches && rClean.length > bestLen) {
      bestLen = rClean.length;
      bestId = r.id;
    }
  }
  if (bestId) currentRootId.value = bestId;
}

function navigateTo(path: string): void {
  if (!path) return;
  currentPath.value = path;
  syncMatchingRoot(path);
  activeSearch.value = "";
  searchQuery.value = "";
  dirSizes.value = {};
  dirSizeLoading.value = {};
  void loadDirectory();
}

function goUp(): void {
  if (!canGoUp.value) return;
  const ceiling = hasSystemRoot.value ? "/" : (currentRoot.value?.path ?? "/");
  let parent = parentPath.value;
  if (!parent || (ceiling !== "/" && !parent.startsWith(ceiling))) {
    const segs = splitPathSegments(currentPath.value);
    parent = segs.length > 1 ? segs[segs.length - 2].path : ceiling;
  }
  if (parent && parent !== currentPath.value) navigateTo(parent);
}

function runFileSearch(): void {
  activeSearch.value = searchQuery.value.trim();
  void loadDirectory();
}

function clearSearch(): void {
  searchQuery.value = "";
  activeSearch.value = "";
  void loadDirectory();
}

function toggleMenu(id: MenuId): void {
  openMenu.value = openMenu.value === id ? null : id;
}

function closeMenus(): void {
  openMenu.value = null;
}

function handleDocumentClick(event: MouseEvent): void {
  const target = event.target as HTMLElement | null;
  if (target && !target.closest(".ru-files-menu-wrap")) closeMenus();
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") openMenu.value = null;
}

function toggleSelect(path: string): void {
  const next = new Set(selected.value);
  if (next.has(path)) next.delete(path);
  else next.add(path);
  selected.value = next;
}

function toggleAll(): void {
  const next = new Set(selected.value);
  if (allSelected.value) {
    for (const e of pagedEntries.value) next.delete(e.path);
  } else {
    for (const e of pagedEntries.value) next.add(e.path);
  }
  selected.value = next;
}

function jumpToPage(): void {
  const n = Number(gotoPage.value);
  if (Number.isFinite(n) && n >= 1 && n <= totalPages.value) {
    page.value = Math.floor(n);
  }
  gotoPage.value = String(page.value);
}

function openDialog(kind: FileDialogKind, opts: Partial<FileDialogRequest> = {}): void {
  closeMenus();
  dialogError.value = null;
  dialog.value = { kind, ...opts };
}

function closeDialog(): void {
  dialog.value = null;
  dialogError.value = null;
}

function openEntry(entry: FileEntry): void {
  if (entry.entry_type === "dir") {
    navigateTo(entry.path);
  } else {
    openDialog("view", { entry });
  }
}

function handleRowDblClick(entry: FileEntry, event: MouseEvent): void {
  const target = event.target as HTMLElement | null;
  if (target && target.closest("button, input")) return;
  openEntry(entry);
}

function openPermissions(entry: FileEntry): void {
  openDialog("permissions", { entry });
}

function openDelete(paths: string[]): void {
  if (paths.length === 0) return;
  openDialog("delete", { paths });
}

function openMultiAction(kind: "copy" | "move" | "delete"): void {
  closeMenus();
  const paths = selectedList.value;
  if (paths.length === 0) return;
  if (kind === "delete") {
    openDelete(paths);
    return;
  }
  openDialog(kind, { paths });
}

function openProtectSelected(): void {
  closeMenus();
  const entry = entries.value.find((e) => selected.value.has(e.path));
  if (selectedCount.value !== 1 || !entry) {
    feedback.value = "Select exactly one file or directory to change protection.";
    return;
  }
  openPermissions(entry);
}

async function calculateDirSize(entry: FileEntry): Promise<void> {
  const ctx = nodeContext();
  if (!ctx) return;
  dirSizeLoading.value = { ...dirSizeLoading.value, [entry.path]: true };
  try {
    const res = await controlPlaneApi.calculateDirectorySize(ctx.token, ctx.nodeId, entry.path);
    dirSizes.value = { ...dirSizes.value, [entry.path]: formatBytes(res.size_bytes) };
  } catch (err) {
    errorMsg.value = describeFileError(err, "Failed to calculate directory size.");
  } finally {
    const next = { ...dirSizeLoading.value };
    delete next[entry.path];
    dirSizeLoading.value = next;
  }
}

async function calculateCurrentSize(): Promise<void> {
  const ctx = nodeContext();
  if (!ctx) return;
  try {
    const res = await controlPlaneApi.calculateDirectorySize(ctx.token, ctx.nodeId, currentPath.value);
    totalSizeBytes.value = res.size_bytes;
  } catch (err) {
    errorMsg.value = describeFileError(err, "Failed to calculate directory size.");
  }
}

async function handleFormSubmit(payload: FileFormPayload): Promise<void> {
  const ctx = nodeContext();
  const dlg = dialog.value;
  if (!ctx || !dlg) return;
  dialogBusy.value = true;
  dialogError.value = null;
  errorMsg.value = null;
  feedback.value = null;
  try {
    switch (payload.kind) {
      case "new-dir":
        await controlPlaneApi.createDirectory(
          ctx.token,
          ctx.nodeId,
          joinRemotePath(currentPath.value, payload.name),
        );
        feedback.value = `Created directory ${payload.name}.`;
        break;
      case "new-file":
        await controlPlaneApi.writeFileContent(
          ctx.token,
          ctx.nodeId,
          joinRemotePath(currentPath.value, payload.name),
          "",
          { overwrite: false },
        );
        feedback.value = `Created file ${payload.name}.`;
        break;
      case "rename": {
        if (!dlg.entry) throw new Error("No entry selected.");
        await controlPlaneApi.renameFileEntry(ctx.token, ctx.nodeId, dlg.entry.path, payload.name);
        feedback.value = `Renamed ${dlg.entry.name} to ${payload.name}.`;
        break;
      }
      case "permissions": {
        if (!dlg.entry) throw new Error("No entry selected.");
        await controlPlaneApi.chmodFileEntry(
          ctx.token,
          ctx.nodeId,
          dlg.entry.path,
          payload.mode,
          payload.protect,
        );
        feedback.value = `Updated permissions for ${dlg.entry.name}.`;
        break;
      }
      case "copy": {
        const paths = dlg.paths ?? (dlg.entry ? [dlg.entry.path] : []);
        await controlPlaneApi.copyFileEntries(ctx.token, ctx.nodeId, paths, payload.targetDir);
        feedback.value = `Copied ${paths.length} item(s) to ${payload.targetDir}.`;
        break;
      }
      case "move": {
        const paths = dlg.paths ?? (dlg.entry ? [dlg.entry.path] : []);
        await controlPlaneApi.moveFileEntries(ctx.token, ctx.nodeId, paths, payload.targetDir);
        feedback.value = `Moved ${paths.length} item(s) to ${payload.targetDir}.`;
        break;
      }
      case "delete": {
        const paths = dlg.paths ?? (dlg.entry ? [dlg.entry.path] : []);
        await controlPlaneApi.deleteFileEntries(ctx.token, ctx.nodeId, paths, payload.permanent);
        feedback.value = `Deleted ${paths.length} item(s).`;
        break;
      }
      case "remote-download":
        await controlPlaneApi.remoteDownloadFile(ctx.token, {
          node_id: ctx.nodeId,
          url: payload.url,
          target_dir: payload.targetDir,
          filename: payload.filename || undefined,
        });
        feedback.value = `Remote download started into ${payload.targetDir}.`;
        break;
    }
    dialog.value = null;
    await loadDirectory();
  } catch (err) {
    dialogError.value = describeFileError(err, "File operation failed.");
  } finally {
    dialogBusy.value = false;
  }
}

async function downloadEntry(entry: FileEntry): Promise<void> {
  const ctx = nodeContext();
  if (!ctx) return;
  errorMsg.value = null;
  feedback.value = null;
  try {
    const blob = await controlPlaneApi.downloadFile(ctx.token, ctx.nodeId, entry.path);
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = entry.name;
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
    feedback.value = `Download started: ${entry.name}.`;
  } catch (err) {
    errorMsg.value = describeFileError(err, "Failed to download file.");
  }
}

function triggerUpload(): void {
  uploadInput.value?.click();
}

async function handleUploadChange(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement;
  const files = input.files ? Array.from(input.files) : [];
  input.value = "";
  if (files.length === 0) return;
  const ctx = nodeContext();
  if (!ctx) return;
  uploading.value = true;
  errorMsg.value = null;
  feedback.value = null;
  try {
    await controlPlaneApi.uploadFiles(ctx.token, ctx.nodeId, currentPath.value, files);
    feedback.value = `Uploaded ${files.length} file(s) to ${currentPath.value}.`;
    await loadDirectory();
  } catch (err) {
    errorMsg.value = describeFileError(err, "Upload failed.");
  } finally {
    uploading.value = false;
  }
}

async function addCurrentFavorite(): Promise<void> {
  closeMenus();
  const ctx = nodeContext();
  if (!ctx) return;
  errorMsg.value = null;
  feedback.value = null;
  try {
    await controlPlaneApi.addFileFavorite(ctx.token, ctx.nodeId, currentPath.value);
    feedback.value = `Added ${currentPath.value} to favorites.`;
  } catch (err) {
    errorMsg.value = describeFileError(err, "Failed to add favorite.");
  }
}

async function handleViewerSaved(message: string): Promise<void> {
  dialog.value = null;
  feedback.value = message;
  await loadDirectory();
}

function handleOpenSearchResult(path: string): void {
  dialog.value = null;
  const parts = path.split("/");
  parts.pop();
  const dir = parts.join("/") || "/";
  navigateTo(dir);
  feedback.value = `Opened directory for ${path}.`;
}

function handleToast(message: string): void {
  feedback.value = message;
  errorMsg.value = null;
}

watch(
  () => fleet.targetNodeForAction?.id ?? null,
  (nodeId, prevNodeId) => {
    if (!nodeId || nodeId === prevNodeId) return;
    currentRootId.value = "";
    void initialize();
  },
);
watch(perPage, () => {
  page.value = 1;
});
watch(totalPages, (n) => {
  if (page.value > n) page.value = n;
});

onMounted(() => {
  document.addEventListener("click", handleDocumentClick);
  window.addEventListener("keydown", handleKeydown);
  void initialize();
});
onBeforeUnmount(() => {
  document.removeEventListener("click", handleDocumentClick);
  window.removeEventListener("keydown", handleKeydown);
});
</script>

<template>
  <section class="ru-page ru-files-page">
    <div class="ru-files-pathbar">
      <div class="ru-files-breadcrumb">
        <button
          type="button"
          class="ru-files-iconbtn"
          aria-label="Go to parent directory"
          :disabled="!canGoUp || loading"
          @click="goUp"
        >
          <ArrowLeft :size="15" />
        </button>
        <nav class="ru-files-crumbs" aria-label="Directory breadcrumb">
          <button
            type="button"
            class="ru-files-crumb"
            :class="{ 'ru-files-crumb--active': currentPath === '/' }"
            @click="navigateTo(hasSystemRoot ? '/' : (currentRoot?.path ?? currentPath))"
          >
            Root dir
          </button>
          <template v-for="crumb in crumbs" :key="crumb.path">
            <ChevronRight :size="14" aria-hidden="true" />
            <button
              type="button"
              class="ru-files-crumb"
              :class="{ 'ru-files-crumb--active': crumb.path === currentPath }"
              @click="navigateTo(crumb.path)"
            >
              {{ crumb.label }}
            </button>
          </template>
        </nav>
        <button
          type="button"
          class="ru-files-iconbtn"
          aria-label="Refresh directory"
          :disabled="loading"
          @click="loadDirectory"
        >
          <RefreshCw :size="14" />
        </button>
      </div>

      <form class="ru-files-search" @submit.prevent="runFileSearch">
        <input
          v-model="searchQuery"
          type="text"
          class="ru-files-input"
          placeholder="Search Files"
          aria-label="Search Files"
        />
        <label class="ru-files-check">
          <input v-model="includeSubdir" type="checkbox" />
          <span>Include subdir</span>
        </label>
        <button type="submit" class="ru-files-searchbtn" aria-label="Search files" :disabled="loading">
          <Search :size="15" />
        </button>
      </form>
    </div>

    <div class="ru-files-toolbar" role="toolbar" aria-label="File operations">
      <div class="ru-files-toolbar__group">
        <button
          type="button"
          class="ru-files-tool"
          :disabled="uploading || !currentPath"
          @click="triggerUpload"
        >
          <Upload :size="14" aria-hidden="true" />
          <span>{{ uploading ? "Uploading..." : "Upload" }}</span>
        </button>
        <input
          ref="uploadInput"
          type="file"
          multiple
          style="display: none"
          aria-hidden="true"
          tabindex="-1"
          @change="handleUploadChange"
        />

        <button
          type="button"
          class="ru-files-tool"
          :disabled="!currentPath"
          @click="openDialog('remote-download')"
        >
          <CloudDownload :size="14" aria-hidden="true" />
          <span>Remote Download</span>
        </button>

        <div class="ru-files-menu-wrap">
          <button
            type="button"
            class="ru-files-tool"
            aria-haspopup="menu"
            :aria-expanded="openMenu === 'new'"
            :disabled="!currentPath"
            @click="toggleMenu('new')"
          >
            <FolderPlus :size="14" aria-hidden="true" />
            <span>New</span>
            <ChevronDown :size="13" aria-hidden="true" />
          </button>
          <div v-if="openMenu === 'new'" class="ru-files-menu" role="menu" aria-label="New">
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              @click="openDialog('new-dir')"
            >
              <FolderPlus :size="14" aria-hidden="true" /> New Directory
            </button>
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              @click="openDialog('new-file')"
            >
              <FilePlus :size="14" aria-hidden="true" /> New Blank File
            </button>
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              disabled
              title="Soft links are not supported yet"
            >
              <Copy :size="14" aria-hidden="true" /> Soft Link
            </button>
          </div>
        </div>

        <button
          type="button"
          class="ru-files-tool"
          :disabled="!currentPath"
          @click="openDialog('search-content')"
        >
          <Search :size="14" aria-hidden="true" />
          <span>Search File Content</span>
        </button>

        <div class="ru-files-menu-wrap">
          <button
            type="button"
            class="ru-files-tool"
            aria-haspopup="menu"
            :aria-expanded="openMenu === 'favorite'"
            :disabled="!currentPath"
            @click="toggleMenu('favorite')"
          >
            <Star :size="14" aria-hidden="true" />
            <span>Favorite</span>
            <ChevronDown :size="13" aria-hidden="true" />
          </button>
          <div v-if="openMenu === 'favorite'" class="ru-files-menu" role="menu" aria-label="Favorite">
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              @click="openDialog('favorites')"
            >
              <Star :size="14" aria-hidden="true" /> Favorite List
            </button>
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              @click="addCurrentFavorite"
            >
              <FolderPlus :size="14" aria-hidden="true" /> Add Current Directory
            </button>
          </div>
        </div>

        <div class="ru-files-menu-wrap">
          <button
            type="button"
            class="ru-files-tool"
            aria-haspopup="menu"
            :aria-expanded="openMenu === 'operations'"
            @click="toggleMenu('operations')"
          >
            <Settings :size="14" aria-hidden="true" />
            <span>File Operations</span>
            <ChevronDown :size="13" aria-hidden="true" />
          </button>
          <div
            v-if="openMenu === 'operations'"
            class="ru-files-menu"
            role="menu"
            aria-label="File Operations"
          >
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              :disabled="selectedCount === 0"
              @click="openMultiAction('copy')"
            >
              <Copy :size="14" aria-hidden="true" /> Copy Selected
            </button>
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              :disabled="selectedCount === 0"
              @click="openMultiAction('move')"
            >
              <Move :size="14" aria-hidden="true" /> Move Selected
            </button>
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              :disabled="selectedCount === 0"
              @click="openMultiAction('delete')"
            >
              <Trash2 :size="14" aria-hidden="true" /> Delete Selected
            </button>
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              @click="closeMenus(); navigateTo(currentRoot?.path ?? currentPath)"
            >
              <Folder :size="14" aria-hidden="true" /> Root Directory
            </button>
            <button
              type="button"
              class="ru-files-menu__item"
              role="menuitem"
              :disabled="selectedCount !== 1"
              @click="openProtectSelected"
            >
              <Lock :size="14" aria-hidden="true" /> File/Dir Protection
            </button>
            <div class="ru-files-menu__hint">Select one item for protection, multiple for copy/move/delete.</div>
          </div>
        </div>
      </div>

      <div class="ru-files-toolbar__group">
        <button type="button" class="ru-files-tool" @click="openDialog('backup')">
          Backup PMSN
        </button>
        <button type="button" class="ru-files-tool" :disabled="!currentPath" @click="openDialog('recycle-bin')">
          <Trash2 :size="14" aria-hidden="true" />
          <span>Recycle Bin</span>
        </button>
        <button
          type="button"
          class="ru-files-tool"
          aria-label="Refresh"
          :disabled="loading"
          @click="loadDirectory"
        >
          <RefreshCw :size="14" aria-hidden="true" />
        </button>
      </div>
    </div>

    <div v-if="feedback" class="ru-surface ru-feedback" role="status">{{ feedback }}</div>
    <div v-if="errorMsg" class="ru-alert" role="alert">
      <span>{{ errorMsg }}</span>
      <button type="button" class="ru-btn ru-btn--secondary" @click="initialize">Retry</button>
    </div>

    <div v-if="activeSearch" class="ru-files-banner" role="status">
      <Search :size="14" aria-hidden="true" />
      <span>
        Showing results for "{{ activeSearch }}" under
        <code class="ru-mono">{{ currentPath }}</code>
      </span>
      <button type="button" class="ru-files-calc" @click="clearSearch">Clear</button>
    </div>

    <div class="ru-table-wrap ru-files-table-wrap">
      <table class="ru-table ru-files-table">
        <thead>
          <tr>
            <th class="ru-files-checkcol">
              <input
                type="checkbox"
                :checked="allSelected"
                :indeterminate.prop="someSelected"
                :disabled="pagedEntries.length === 0"
                aria-label="Select all entries"
                @change="toggleAll"
              />
            </th>
            <th>File Name</th>
            <th>Protected</th>
            <th>Owner</th>
            <th>Size</th>
            <th>Modified Time</th>
            <th>Ps</th>
            <th>Operation</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="loading">
            <td colspan="8">
              <div class="ru-files-empty">
                <span class="ru-spinner" aria-hidden="true" /> Loading directory...
              </div>
            </td>
          </tr>
          <tr v-else-if="entries.length === 0">
            <td colspan="8">
              <div class="ru-files-empty">
                <p class="ru-files-empty__title">{{ emptyState.title }}</p>
                <p class="ru-files-empty__desc">{{ emptyState.desc }}</p>
              </div>
            </td>
          </tr>
          <tr
            v-for="entry in pagedEntries"
            v-else
            :key="entry.path"
            :class="{ 'is-selected': selected.has(entry.path) }"
            @dblclick="handleRowDblClick(entry, $event)"
          >
            <td class="ru-files-checkcol">
              <input
                type="checkbox"
                :checked="selected.has(entry.path)"
                :aria-label="`Select ${entry.name}`"
                @change="toggleSelect(entry.path)"
              />
            </td>
            <td>
              <div class="ru-files-name">
                <button type="button" class="ru-files-entrybtn" @click="openEntry(entry)">
                  <component
                    :is="entry.entry_type === 'dir' ? Folder : FileText"
                    :size="16"
                    class="ru-files-entryicon"
                    :class="
                      entry.entry_type === 'dir'
                        ? 'ru-files-entryicon--dir'
                        : 'ru-files-entryicon--file'
                    "
                    aria-hidden="true"
                  />
                  <span class="ru-files-entryname">{{ entry.name }}</span>
                </button>
              </div>
            </td>
            <td>
              <button
                type="button"
                class="ru-files-protect"
                :class="{ 'ru-files-protect--locked': entry.protected }"
                :title="entry.protected ? 'Protected — click to change permissions' : 'Unprotected — click to change permissions'"
                @click="openPermissions(entry)"
              >
                <span>{{ entry.protected ? "Protected" : "Unprotected" }}</span>
                <Lock v-if="entry.protected" :size="12" aria-hidden="true" />
                <LockOpen v-else :size="12" aria-hidden="true" />
              </button>
            </td>
            <td class="ru-mono">{{ entry.mode }} / {{ entry.owner }}</td>
            <td>
              <template v-if="entry.entry_type === 'dir'">
                <span v-if="dirSizes[entry.path]" class="ru-mono">{{ dirSizes[entry.path] }}</span>
                <button
                  v-else
                  type="button"
                  class="ru-files-calc"
                  :disabled="dirSizeLoading[entry.path]"
                  @click="calculateDirSize(entry)"
                >
                  {{ dirSizeLoading[entry.path] ? "Calculating..." : "Calculate" }}
                </button>
              </template>
              <span v-else class="ru-mono">{{ formatBytes(entry.size_bytes) }}</span>
            </td>
            <td class="ru-mono">{{ formatTimestamp(entry.modified_at) }}</td>
            <td class="ru-files-meta">{{ entry.description ?? "" }}</td>
            <td>
              <div class="ru-files-rowops">
                <button
                  v-if="entry.entry_type === 'file'"
                  type="button"
                  class="ru-files-rowop"
                  title="Edit / View"
                  :aria-label="`Edit or view ${entry.name}`"
                  @click="openDialog('view', { entry })"
                >
                  <Eye :size="15" />
                </button>
                <button
                  type="button"
                  class="ru-files-rowop"
                  title="Rename"
                  :aria-label="`Rename ${entry.name}`"
                  @click="openDialog('rename', { entry })"
                >
                  <Pencil :size="14" />
                </button>
                <button
                  type="button"
                  class="ru-files-rowop"
                  title="Permissions"
                  :aria-label="`Permissions for ${entry.name}`"
                  @click="openPermissions(entry)"
                >
                  <Settings :size="14" />
                </button>
                <button
                  type="button"
                  class="ru-files-rowop"
                  title="Copy"
                  :aria-label="`Copy ${entry.name}`"
                  @click="openDialog('copy', { entry })"
                >
                  <Copy :size="14" />
                </button>
                <button
                  type="button"
                  class="ru-files-rowop"
                  title="Move"
                  :aria-label="`Move ${entry.name}`"
                  @click="openDialog('move', { entry })"
                >
                  <Move :size="14" />
                </button>
                <button
                  v-if="entry.entry_type === 'file'"
                  type="button"
                  class="ru-files-rowop"
                  title="Download"
                  :aria-label="`Download ${entry.name}`"
                  @click="downloadEntry(entry)"
                >
                  <Download :size="14" />
                </button>
                <button
                  type="button"
                  class="ru-files-rowop ru-files-rowop--danger"
                  title="Delete"
                  :aria-label="`Delete ${entry.name}`"
                  @click="openDelete([entry.path])"
                >
                  <Trash2 :size="14" />
                </button>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <footer class="ru-files-footer">
      <div>
        Total {{ totalDirs }} directories, {{ totalFiles }} files, File size:
        <button
          v-if="totalSizeLabel === 'Calculate'"
          type="button"
          class="ru-files-calc"
          :disabled="!currentPath"
          @click="calculateCurrentSize"
        >
          Calculate
        </button>
        <span v-else class="ru-mono">{{ totalSizeLabel }}</span>
      </div>

      <div class="ru-files-pager">
        <button
          type="button"
          class="ru-files-pagebtn"
          :disabled="page <= 1"
          aria-label="Previous page"
          @click="page -= 1"
        >
          ‹
        </button>
        <button
          v-for="n in pageNumbers"
          :key="n"
          type="button"
          class="ru-files-pagebtn"
          :class="{ 'ru-files-pagebtn--active': n === page }"
          :aria-current="n === page ? 'page' : undefined"
          @click="page = n"
        >
          {{ n }}
        </button>
        <button
          type="button"
          class="ru-files-pagebtn"
          :disabled="page >= totalPages"
          aria-label="Next page"
          @click="page += 1"
        >
          ›
        </button>
        <select v-model.number="perPage" class="ru-files-pagesize" aria-label="Items per page">
          <option :value="10">10 / page</option>
          <option :value="20">20 / page</option>
          <option :value="50">50 / page</option>
          <option :value="100">100 / page</option>
        </select>
        <label class="ru-files-goto">
          <span>Goto</span>
          <input
            v-model="gotoPage"
            type="text"
            inputmode="numeric"
            aria-label="Go to page"
            @keydown.enter.prevent="jumpToPage"
            @blur="jumpToPage"
          />
        </label>
        <span>Total {{ totalEntries }}</span>
      </div>
    </footer>

    <FileEntryDialogs
      v-if="formDialog"
      :dialog="formDialog"
      :current-path="currentPath"
      :busy="dialogBusy"
      :error="dialogError"
      @close="closeDialog"
      @submit="handleFormSubmit"
    />

    <FileViewerDialog
      v-if="dialog?.kind === 'view' && dialog.entry && fleet.authToken && fleet.targetNodeForAction"
      :entry="dialog.entry"
      :node-id="fleet.targetNodeForAction.id"
      :token="fleet.authToken"
      @close="closeDialog"
      @saved="handleViewerSaved"
    />

    <FileSearchDialog
      v-if="dialog?.kind === 'search-content' && fleet.authToken && fleet.targetNodeForAction"
      :node-id="fleet.targetNodeForAction.id"
      :token="fleet.authToken"
      :current-path="currentPath"
      @close="closeDialog"
      @open-file="handleOpenSearchResult"
    />

    <FileFavoritesDialog
      v-if="dialog?.kind === 'favorites' && fleet.authToken && fleet.targetNodeForAction"
      :node-id="fleet.targetNodeForAction.id"
      :token="fleet.authToken"
      :current-path="currentPath"
      @close="closeDialog"
      @navigate="(p) => { closeDialog(); navigateTo(p); }"
      @notify="handleToast"
    />

    <FileRecycleBinDialog
      v-if="dialog?.kind === 'recycle-bin' && fleet.authToken && fleet.targetNodeForAction"
      :node-id="fleet.targetNodeForAction.id"
      :token="fleet.authToken"
      @close="closeDialog"
      @notify="handleToast"
    />
  </section>
</template>

<style scoped>
.ru-feedback {
  padding: var(--space-3) var(--space-4);
  border-left: 3px solid var(--color-status-healthy);
}
</style>
