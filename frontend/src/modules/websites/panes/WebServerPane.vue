<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { AlertTriangle, RotateCcw } from "lucide-vue-next";
import { useSiteSettingsContext } from "../useSiteSettings";

const { settings, busy, pendingAction, saveWebServer, notify } = useSiteSettingsContext();

const target = ref<"nginx" | "apache">("nginx");

const webserverOptions = computed(() => {
  const list = settings.value?.available_webservers ?? [];
  const options = list.length > 0 ? list : ["nginx", "apache"];
  return options.filter((v): v is "nginx" | "apache" => v === "nginx" || v === "apache");
});

watch(
  () => settings.value?.webserver,
  (ws) => {
    if (ws) target.value = ws;
  },
  { immediate: true },
);

function currentLabel(ws: "nginx" | "apache" | undefined): string {
  if (ws === "apache") return "Apache";
  return "Nginx";
}

async function handleSave(): Promise<void> {
  await saveWebServer(target.value);
}

function handleRollback(): void {
  notify(
    "error",
    "Rollback is not available in Red Union yet. Switch the web server explicitly with Save if you need to revert.",
  );
}
</script>

<template>
  <div class="ru-site-pane">
    <h3 class="ru-site-pane__title">Web Server</h3>

    <div class="ru-site-warn" role="note">
      <AlertTriangle :size="16" aria-hidden="true" />
      <div>
        <strong>Multi-WebServer Hosting</strong>
        <p>
          This site can be served by Nginx or Apache. Switching reloads the active virtual host through a
          typed backend operation and keeps the other server's configuration intact.
        </p>
      </div>
    </div>

    <div class="ru-site-card">
      <div class="ru-site-card__row">
        <div>
          <div class="ru-site-label">Current web server</div>
          <div class="ru-site-current">
            Current {{ currentLabel(settings?.webserver) }}
            <span class="ru-badge ru-badge--healthy">
              <span class="ru-badge__dot" aria-hidden="true" />
              Active
            </span>
          </div>
        </div>
        <button type="button" class="ru-btn ru-btn--secondary" :disabled="busy" @click="handleRollback">
          <RotateCcw :size="14" aria-hidden="true" /> Rollback
        </button>
      </div>
    </div>

    <div class="ru-site-field">
      <label class="ru-site-label" for="webserver-select">Switch web server</label>
      <div class="ru-site-inline">
        <select id="webserver-select" v-model="target" class="ru-select" :disabled="busy">
          <option v-for="ws in webserverOptions" :key="ws" :value="ws">
            {{ currentLabel(ws) }}
          </option>
        </select>
        <button
          type="button"
          class="ru-btn ru-btn--primary"
          :disabled="busy || target === settings?.webserver"
          @click="handleSave"
        >
          {{ pendingAction === "Web server" ? "Saving..." : "Save" }}
        </button>
      </div>
      <p class="ru-site-hint">
        The backend validates the target web server configuration before switching traffic.
      </p>
    </div>

    <ul class="ru-site-hints">
      <li>SSL certificates, PHP version and rewrite rules are preserved across switches.</li>
      <li>If validation fails, the previous web server stays active and an error is reported.</li>
    </ul>
  </div>
</template>
