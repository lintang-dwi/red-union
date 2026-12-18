<script setup lang="ts">
import { ref, watch } from "vue";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, saveHotlink } = useSiteSettingsContext();

const enabled = ref(false);
const urlSuffixes = ref("");
const accessDomains = ref("");
const responseCode = ref(404);
const allowEmptyReferer = ref(true);
const localError = ref<string | null>(null);

watch(
  () => settings.value?.hotlink,
  (hotlink) => {
    if (!hotlink) return;
    enabled.value = hotlink.enabled;
    urlSuffixes.value = hotlink.url_suffixes;
    accessDomains.value = hotlink.access_domains;
    responseCode.value = hotlink.response_code;
    allowEmptyReferer.value = hotlink.allow_empty_referer;
  },
  { immediate: true, deep: true },
);

function splitList(value: string, separator: RegExp): string[] {
  return value
    .split(separator)
    .map((item) => item.trim())
    .filter(Boolean);
}

async function handleSave(): Promise<void> {
  localError.value = null;
  const code = Number(responseCode.value);
  if (![403, 404].includes(code)) {
    localError.value = "Response code must be 403 or 404.";
    return;
  }
  const suffixes = splitList(urlSuffixes.value, /[\s,]+/).map((s) => s.replace(/^\./, "").toLowerCase());
  const domains = splitList(accessDomains.value, /[\r\n,]+/);
  if (suffixes.length > 30) {
    localError.value = "Add at most 30 URL suffixes.";
    return;
  }
  const invalidSuffix = suffixes.find((s) => !/^[a-z0-9]{1,10}$/.test(s));
  if (invalidSuffix !== undefined) {
    localError.value = `Suffix "${invalidSuffix}" must be 1-10 ASCII letters or digits (for example jpg).`;
    return;
  }
  if (domains.length > 50) {
    localError.value = "Add at most 50 access domains.";
    return;
  }
  if (enabled.value && suffixes.length === 0) {
    localError.value = "Add at least one URL suffix (for example jpg,png) before enabling hotlink protection.";
    return;
  }
  await saveHotlink({
    enabled: enabled.value,
    url_suffixes: suffixes.join(","),
    access_domains: domains.join("\n"),
    response_code: code,
    allow_empty_referer: allowEmptyReferer.value,
  });
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Hotlink Protection</h3>

    <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>

    <div class="ru-site-form-grid">
      <label class="ru-site-label" for="hotlink-suffix">URL suffix</label>
      <input
        id="hotlink-suffix"
        v-model="urlSuffixes"
        type="text"
        class="ru-input ru-mono"
        placeholder="jpg,jpeg,png,gif,webp,svg"
        :disabled="busy"
      />

      <label class="ru-site-label" for="hotlink-domains">Access domain</label>
      <textarea
        id="hotlink-domains"
        v-model="accessDomains"
        class="ru-input ru-mono"
        rows="5"
        placeholder="example.org&#10;*.allowed.example"
        :disabled="busy"
      />

      <label class="ru-site-label" for="hotlink-response">Response</label>
      <select id="hotlink-response" v-model.number="responseCode" class="ru-select ru-site-select-sm" :disabled="busy">
        <option :value="404">404</option>
        <option :value="403">403</option>
      </select>
    </div>

    <div class="ru-site-field">
      <span class="ru-site-label">Options</span>
      <label class="ru-site-check">
        <input v-model="enabled" type="checkbox" :disabled="busy" />
        <span>Enable hotlink protection</span>
      </label>
      <label class="ru-site-check">
        <input v-model="allowEmptyReferer" type="checkbox" :disabled="busy" />
        <span>Allow empty HTTP_REFERER requests</span>
      </label>
    </div>

    <div class="ru-site-actions">
      <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="handleSave">
        {{ pendingAction === "Hotlink protection" ? "Saving..." : "Save" }}
      </button>
    </div>

    <ul class="ru-site-hints">
      <li>URL suffix: comma-separated file extensions (1-10 ASCII letters/digits, up to 30) protected against hotlinking.</li>
      <li>Access domain: one allowed referring domain per line (up to 50, wildcards such as *.example.com are allowed).</li>
      <li>Allow empty HTTP_REFERER requests lets direct browser visits load the protected files.</li>
      <li>Response code must be 403 or 404.</li>
    </ul>
  </div>
</template>
