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
    const res = await fetch("/api/v1/setup/initialize", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        username: username.value.trim(),
        password: password.value,
      }),
    });
    if (!res.ok) {
      const body = (await res.json().catch(() => ({}))) as { error?: { message?: string } };
      throw new Error(body.error?.message ?? "Setup failed.");
    }
    const data = (await res.json()) as { token: string; user: typeof fleet.currentUser };
    fleet.authToken = data.token;
    fleet.currentUser = data.user;
    fleet.needsSetup = false;
    window.localStorage.setItem("red_union_session_token", data.token);
    await fleet.refreshAll();
  } catch (err) {
    errorMsg.value = err instanceof Error ? err.message : "Failed to initialize Red Union.";
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="ru-setup-wrap">
    <form class="ru-surface ru-setup-card" @submit.prevent="submitSetup">
      <div class="ru-setup-brand">
        <div class="ru-brand-mark" aria-hidden="true" />
        <span class="ru-eyebrow">Initial Setup Wizard</span>
      </div>
      <h1 class="ru-page-title">Initialize Red Union</h1>
      <p class="ru-page-subtitle">
        Create the first Administrator account to secure your Control Plane. This wizard disables itself once completed.
      </p>

      <div v-if="errorMsg" class="ru-alert" role="alert">{{ errorMsg }}</div>

      <input
        v-model="username"
        type="text"
        class="ru-input"
        placeholder="Admin username (min 3 chars)"
        required
      />
      <input
        v-model="password"
        type="password"
        class="ru-input"
        placeholder="Admin password (min 8 chars)"
        required
      />
      <button type="submit" class="ru-btn ru-btn--primary" :disabled="busy">
        {{ busy ? "Creating Admin..." : "Complete Setup" }}
      </button>
    </form>
  </div>
</template>

<style scoped>
.ru-setup-wrap {
  min-height: 100vh;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--space-4);
  background: var(--color-canvas);
}

.ru-setup-card {
  width: 100%;
  max-width: 420px;
  padding: var(--space-6);
  border-top: 3px solid var(--color-brand-primary);
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-setup-brand {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.ru-brand-mark {
  width: 12px;
  height: 12px;
  background: var(--color-brand-primary);
  border-radius: var(--radius-sm);
}

.ru-input {
  min-height: 38px;
  padding: 0 var(--space-3);
  border: 1px solid var(--color-border-strong);
  border-radius: var(--radius-md);
  background: var(--color-surface-subtle);
  color: var(--color-text-primary);
  font-family: var(--font-sans);
  font-size: 14px;
}
</style>
