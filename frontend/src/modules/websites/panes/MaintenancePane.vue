<script setup lang="ts">
import { ref, watch } from "vue";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, saveMaintenance } = useSiteSettingsContext();

const enabled = ref(false);
const template = ref<"default" | "custom">("default");
const title = ref("");
const heading = ref("");
const text1 = ref("");
const text2 = ref("");
const socialLinks = ref("");
const autoRecoveryMinutes = ref(0);
const localError = ref<string | null>(null);

watch(
  () => settings.value?.maintenance,
  (m) => {
    if (!m) return;
    enabled.value = m.enabled;
    template.value = m.template;
    title.value = m.title;
    heading.value = m.heading;
    text1.value = m.text1;
    text2.value = m.text2;
    socialLinks.value = m.social_links;
    autoRecoveryMinutes.value = m.auto_recovery_minutes;
  },
  { immediate: true, deep: true },
);

async function handleSave(): Promise<void> {
  localError.value = null;
  if (enabled.value && !title.value.trim()) {
    localError.value = "Browser Page Title is required while maintenance mode is enabled.";
    return;
  }
  if (title.value.length > 200) {
    localError.value = "Browser Page Title must be 200 characters or fewer.";
    return;
  }
  if (heading.value.length > 200) {
    localError.value = "Heading must be 200 characters or fewer.";
    return;
  }
  if (text1.value.length > 4000 || text2.value.length > 4000) {
    localError.value = "Text blocks must be 4000 characters or fewer.";
    return;
  }
  const links = socialLinks.value
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);
  if (links.length > 10) {
    localError.value = "Add at most 10 social network links.";
    return;
  }
  const invalidLink = links.find((l) => !/^https?:\/\/[^\s]+$/i.test(l));
  if (invalidLink !== undefined) {
    localError.value = `Social link "${invalidLink}" must be an http(s):// URL (one per line, without a label).`;
    return;
  }
  const minutes = Number(autoRecoveryMinutes.value);
  if (!Number.isInteger(minutes) || minutes < 0 || minutes > 10080) {
    localError.value = "Auto-recovery time must be a whole number of minutes between 0 and 10080.";
    return;
  }
  await saveMaintenance({
    enabled: enabled.value,
    template: template.value,
    title: title.value.trim(),
    heading: heading.value.trim(),
    text1: text1.value,
    text2: text2.value,
    social_links: links.join("\n"),
    auto_recovery_minutes: minutes,
  });
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Maintenance Mode</h3>

    <div v-if="localError" class="ru-alert" role="alert">{{ localError }}</div>

    <div class="ru-site-field">
      <label class="ru-site-check ru-site-check--strong">
        <input v-model="enabled" type="checkbox" :disabled="busy" />
        <span>Enable maintenance mode</span>
      </label>
      <p class="ru-site-hint">
        While enabled, visitors receive a maintenance page and site traffic is paused for public requests.
      </p>
    </div>

    <div class="ru-site-field">
      <span class="ru-site-label">Template</span>
      <div class="ru-seg-toggle" role="group" aria-label="Maintenance template">
        <button
          type="button"
          class="ru-seg-toggle__btn"
          :class="{ 'ru-seg-toggle__btn--active': template === 'default' }"
          :aria-pressed="template === 'default'"
          :disabled="busy"
          @click="template = 'default'"
        >
          Default
        </button>
        <button
          type="button"
          class="ru-seg-toggle__btn"
          :class="{ 'ru-seg-toggle__btn--active': template === 'custom' }"
          :aria-pressed="template === 'custom'"
          :disabled="busy"
          @click="template = 'custom'"
        >
          Custom
        </button>
      </div>
    </div>

    <div class="ru-site-form-grid">
      <label class="ru-site-label" for="maint-title">Browser Page Title</label>
      <input
        id="maint-title"
        v-model="title"
        type="text"
        class="ru-input"
        placeholder="Site under maintenance"
        :disabled="busy"
      />

      <label class="ru-site-label" for="maint-heading">Heading</label>
      <input
        id="maint-heading"
        v-model="heading"
        type="text"
        class="ru-input"
        placeholder="We will be back soon"
        :disabled="busy"
      />

      <label class="ru-site-label" for="maint-text1">Text Block 1 (Larger)</label>
      <textarea
        id="maint-text1"
        v-model="text1"
        class="ru-input"
        rows="3"
        placeholder="We are performing scheduled maintenance."
        :disabled="busy"
      />

      <label class="ru-site-label" for="maint-text2">Text Block 2 (Smaller)</label>
      <textarea
        id="maint-text2"
        v-model="text2"
        class="ru-input"
        rows="2"
        placeholder="We will be back shortly."
        :disabled="busy"
      />

      <label class="ru-site-label" for="maint-social">Social Network Links</label>
      <textarea
        id="maint-social"
        v-model="socialLinks"
        class="ru-input ru-mono"
        rows="3"
        placeholder="https://twitter.com/example&#10;https://github.com/example"
        :disabled="busy"
      />

      <label class="ru-site-label" for="maint-recovery">Auto-recovery (minutes)</label>
      <input
        id="maint-recovery"
        v-model.number="autoRecoveryMinutes"
        type="number"
        min="0"
        max="10080"
        step="1"
        class="ru-input ru-mono"
        :disabled="busy"
      />
    </div>

    <div class="ru-site-actions">
      <button type="button" class="ru-btn ru-btn--primary" :disabled="busy" @click="handleSave">
        {{ pendingAction && pendingAction.includes("maintenance") ? "Saving..." : "Save" }}
      </button>
    </div>

    <ul class="ru-site-hints">
      <li>Auto-recovery is specified in minutes (0-10080, 0 keeps maintenance mode active until manually disabled).</li>
      <li>Social Network Links: one http(s):// URL per line, up to 10 links.</li>
      <li>The custom template renders the heading, text blocks, and social links. Background images are not supported by the backend yet.</li>
    </ul>
  </div>
</template>
