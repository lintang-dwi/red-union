<script setup lang="ts">
import { ref } from "vue";
import { useFleetStore } from "@/stores/fleet";

const fleet = useFleetStore();
const username = ref("admin");
const password = ref("");
const errorMsg = ref<string | null>(null);
const busy = ref(false);

async function submitSetup(): Promise<void> {
  errorMsg.value = null;
  busy.value = true;
  try {
    await fleet.initializeSetup(username.value.trim(), password.value);
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to initialize Red Union.";
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <main class="ru-setup-wrap">
    <form class="ru-surface ru-setup-card" @submit.prevent="submitSetup">
      <div class="ru-setup-brand">
        <div class="ru-brand-emblem" aria-hidden="true">
          <svg viewBox="0 0 20 20" width="16" height="16" fill="none">
            <rect x="2" y="2" width="7" height="7" rx="1.5" fill="currentColor" />
            <rect x="11" y="2" width="7" height="7" rx="1.5" fill="currentColor" fill-opacity="0.55" />
            <rect x="2" y="11" width="16" height="7" rx="1.5" fill="currentColor" />
          </svg>
        </div>
        <span class="ru-eyebrow">Initial Setup Wizard</span>
      </div>
      <h1 class="ru-page-title">Initialize Red Union<span class="ru-title-dot">.</span></h1>
      <p class="ru-page-subtitle">
        Create the first Administrator account to secure your Control Plane. This wizard disables itself once completed.
      </p>

      <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

      <div class="ru-field">
        <label class="ru-field__label" for="setup-username">Admin username</label>
        <input
          id="setup-username"
          v-model="username"
          type="text"
          class="ru-input ru-mono"
          placeholder="Admin username (min 3 chars)"
          required
        />
      </div>
      <div class="ru-field">
        <label class="ru-field__label" for="setup-password">Admin password</label>
        <input
          id="setup-password"
          v-model="password"
          type="password"
          class="ru-input"
          placeholder="Admin password (min 8 chars)"
          required
        />
      </div>
      <button type="submit" class="ru-btn ru-btn--primary ru-setup-submit" :disabled="busy">
        {{ busy ? "Creating Admin..." : "Complete Setup" }}
      </button>
    </form>
  </main>
</template>

<style scoped>
.ru-setup-wrap {
  min-height: 100vh;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--space-4);
  background: var(--color-shell-bg);
}

.ru-setup-card {
  width: 100%;
  max-width: 440px;
  padding: var(--space-6);
  border-top: 3px solid var(--color-brand-primary);
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-setup-brand {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.ru-brand-emblem {
  width: 30px;
  height: 30px;
  border-radius: var(--radius-md);
  background: var(--color-brand-primary);
  color: var(--color-on-brand);
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.ru-setup-submit {
  width: 100%;
  min-height: 40px;
}
</style>
