<script setup lang="ts">
import { ref, watch } from "vue";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, updateDirectory } = useSiteSettingsContext();

const subdirectory = ref("");
const runningDir = ref("");
const antiXss = ref(false);
const writeAccessLog = ref(true);
const localError = ref<string | null>(null);

watch(
  () => settings.value?.directory,
  (dir) => {
    if (!dir) return;
    subdirectory.value = dir.subdirectory;
    runningDir.value = dir.running_directory;
    antiXss.value = dir.anti_xss;
    writeAccessLog.value = dir.write_access_log;
  },
  { immediate: true, deep: true },
);

function validateRelativePath(value: string, label: string, allowRoot: boolean): string | null {
  if (value === "") return allowRoot ? null : null;
  if (value === "/") {
    return allowRoot ? null : `${label} must be a relative path without a leading '/'.`;
  }
  if (value.startsWith("/")) {
    return `${label} must be a relative path without a leading '/'.`;
  }
  if (value.includes("..")) return `${label} cannot contain '..' segments.`;
  if (/[\s\u0000-\u001f]/.test(value)) return `${label} cannot contain spaces or control characters.`;
  if (!/^[A-Za-z0-9._/-]+$/.test(value)) return `${label} contains unsupported characters.`;
  return null;
}

async function saveSubdirectory(): Promise<void> {
  localError.value = null;
  const value = subdirectory.value.trim().replace(/^\/+|\/+$/g, "");
  const err = validateRelativePath(value, "Subdirectory", false);
  if (err) {
    localError.value = err;
    return;
  }
  await updateDirectory({ subdirectory: value }, "Subdirectory");
}

async function saveRunningDirectory(): Promise<void> {
  localError.value = null;
  const value = runningDir.value.trim();
  const err = validateRelativePath(value, "Running directory", true);
  if (err) {
    localError.value = err;
    return;
  }
  await updateDirectory({ running_directory: value || "/" }, "Running directory");
}

async function saveAccessFlags(): Promise<void> {
  localError.value = null;
  await updateDirectory(
    {
      anti_xss: antiXss.value,
      write_access_log: writeAccessLog.value,
    },
    "Directory access settings",
  );
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Directory</h3>

    <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>

    <dl class="ru-site-kv">
      <dt>Site directory</dt>
      <dd class="ru-mono">{{ settings?.directory.site_directory || "-" }}</dd>
      <dt>Effective document root</dt>
      <dd class="ru-mono">{{ settings?.directory.effective_document_root || "-" }}</dd>
    </dl>

    <div class="ru-site-field">
      <label class="ru-site-label" for="site-subdirectory-input">Subdirectory</label>
      <div class="ru-site-inline">
        <input
          id="site-subdirectory-input"
          v-model="subdirectory"
          type="text"
          class="ru-input ru-mono"
          :disabled="busy"
          placeholder="public (leave empty for site root)"
        />
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="busy"
          @click="saveSubdirectory"
        >
          Save
        </button>
      </div>
      <p class="ru-site-hint">
        Optional relative subdirectory under the site directory that becomes the document root for this
        site.
      </p>
    </div>

    <div class="ru-site-field">
      <label class="ru-site-label" for="site-running-dir">Running directory</label>
      <div class="ru-site-inline">
        <input
          id="site-running-dir"
          v-model="runningDir"
          type="text"
          class="ru-input ru-mono"
          :disabled="busy"
          placeholder="/ (site root)"
        />
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="busy"
          @click="saveRunningDirectory"
        >
          Save
        </button>
      </div>
      <p class="ru-site-hint">
        Relative directory (or "/") that the web server resolves for requests. The site directory itself
        is derived from the website record and cannot be moved from this dialog.
      </p>
    </div>

    <div class="ru-site-field">
      <span class="ru-site-label">Directory options</span>
      <label class="ru-site-check">
        <input v-model="antiXss" type="checkbox" :disabled="busy" />
        <span>Anti-XSS (escape special characters in rendered parameters)</span>
      </label>
      <label class="ru-site-check">
        <input v-model="writeAccessLog" type="checkbox" :disabled="busy" />
        <span>Write access log for this site</span>
      </label>
      <div class="ru-site-actions">
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="busy"
          @click="saveAccessFlags"
        >
          Save
        </button>
      </div>
    </div>

    <div class="ru-site-warn" role="note">
      Subdirectory-to-domain bindings and per-directory password access are not available on the backend
      yet. Use the Limit access tab to protect paths with basic authentication.
    </div>
  </div>
</template>
