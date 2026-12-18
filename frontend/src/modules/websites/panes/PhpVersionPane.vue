<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useSitePhpVersions, useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, savePhpVersion, saveSessionIsolation, notify } =
  useSiteSettingsContext();
const installedPhpVersions = useSitePhpVersions();

const phpChoice = ref("none");
const sessionIsolation = ref(false);

watch(
  () => settings.value?.php_version,
  (value) => {
    phpChoice.value = value ?? "none";
  },
  { immediate: true },
);

watch(
  () => settings.value?.session_isolation,
  (value) => {
    sessionIsolation.value = Boolean(value);
  },
  { immediate: true },
);

const phpOptions = computed(() => {
  const versions = new Set<string>(installedPhpVersions.value);
  for (const ver of settings.value?.available_php_versions ?? []) versions.add(ver);
  if (settings.value?.php_version) versions.add(settings.value.php_version);
  return [...versions].sort();
});

async function handleSwitch(): Promise<void> {
  await savePhpVersion(phpChoice.value === "none" ? null : phpChoice.value);
}

async function handleSaveSession(): Promise<void> {
  await saveSessionIsolation(sessionIsolation.value);
}

function explainSetting(): void {
  notify(
    "success",
    "Per-site PHP settings (php.ini overrides, disabled functions, upload limits) are managed from Software Center → PHP.",
  );
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">PHP version</h3>

    <div class="ru-site-field">
      <label class="ru-site-label" for="php-version-select">PHP version</label>
      <div class="ru-site-inline">
        <select id="php-version-select" v-model="phpChoice" class="ru-select" :disabled="busy">
          <option v-for="ver in phpOptions" :key="ver" :value="ver">PHP-{{ ver }}</option>
          <option value="none">Static (No PHP)</option>
        </select>
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="busy || phpChoice === (settings?.php_version ?? 'none')"
          @click="handleSwitch"
        >
          {{ pendingAction === "PHP version" ? "Switching..." : "Switch" }}
        </button>
        <button type="button" class="ru-btn ru-btn--secondary" :disabled="busy" @click="explainSetting">
          Setting
        </button>
      </div>
      <p class="ru-site-hint">
        Changing the PHP version reloads the website's PHP-FPM pool through the control plane. Site files
        and databases are not modified.
      </p>
    </div>

    <div class="ru-site-field">
      <span class="ru-site-label">Session isolation</span>
      <label class="ru-site-check">
        <input v-model="sessionIsolation" type="checkbox" :disabled="busy" />
        <span>Enable PHP session isolation for this site</span>
      </label>
      <p class="ru-site-hint">
        Stores PHP session files in a per-site <code class="ru-mono">session.save_path</code> so sessions
        from other websites on the same node cannot be read.
      </p>
      <div class="ru-site-actions">
        <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="handleSaveSession">
          {{ pendingAction === "Session isolation" ? "Saving..." : "Save" }}
        </button>
      </div>
    </div>

    <ul class="ru-site-hints">
      <li>Available PHP versions come from the backend supported list and the node's installed software inventory.</li>
      <li>PHP-FPM and extensions are installed from Software Center.</li>
      <li>Static sites receive a web server config without a PHP-FPM upstream.</li>
    </ul>
  </div>
</template>
