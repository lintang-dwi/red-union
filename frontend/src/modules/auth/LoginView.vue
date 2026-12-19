<script setup lang="ts">
import { onMounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { controlPlaneApi } from "@/services/apiClient";
import { useFleetStore } from "@/stores/fleet";
import SetupWizardView from "@/modules/settings/SetupWizardView.vue";

const fleet = useFleetStore();
const route = useRoute();
const router = useRouter();

const needsSetup = ref(false);
const username = ref("");
const password = ref("");
const authError = ref<string | null>(null);
const signingIn = ref(false);

async function submitLogin(): Promise<void> {
  authError.value = null;
  signingIn.value = true;
  try {
    await fleet.login(username.value.trim(), password.value);
    password.value = "";
  } catch (err) {
    authError.value = err instanceof Error ? err.message : "Sign-in failed.";
  } finally {
    signingIn.value = false;
  }
}

// On first run (no admin account yet), show the setup wizard instead of the
// sign-in form so the Control Plane can be initialized.
onMounted(async () => {
  try {
    const status = await controlPlaneApi.getSetupStatus();
    needsSetup.value = Boolean(status.needs_setup);
    fleet.needsSetup = needsSetup.value;
  } catch {
    needsSetup.value = false;
  }
});

// Redirect to the originally requested page once a session exists (covers
// both sign-in and first-run setup completing).
watch(
  () => fleet.authToken,
  (token) => {
    if (token) {
      const redirect = typeof route.query.redirect === "string" ? route.query.redirect : "/";
      void router.push(redirect);
    }
  },
);
</script>

<template>
  <SetupWizardView v-if="needsSetup" />
  <main v-else class="ru-login">
    <div class="ru-surface ru-login__card">
      <div class="ru-login__brand">
        <div class="ru-brand-mark" aria-hidden="true" />
        <span class="ru-brand-text">RED UNION</span>
      </div>

      <h1 class="ru-login__title">Sign in</h1>
      <p class="ru-login__subtitle">
        Authenticate with your Control Plane account. Your role (Admin, Operator, or Viewer)
        determines which operations you can perform.
      </p>

      <div v-if="authError" class="ru-alert" role="alert">{{ authError }}</div>

      <form class="ru-login__form" @submit.prevent="submitLogin">
        <div class="ru-field">
          <label class="ru-field__label" for="login-username">Username</label>
          <input
            id="login-username"
            v-model="username"
            type="text"
            class="ru-input ru-mono"
            autocomplete="username"
            required
            autofocus
          />
        </div>
        <div class="ru-field">
          <label class="ru-field__label" for="login-password">Password</label>
          <input
            id="login-password"
            v-model="password"
            type="password"
            class="ru-input"
            autocomplete="current-password"
            required
          />
        </div>
        <button type="submit" class="ru-btn ru-btn--primary ru-login__submit" :disabled="signingIn">
          {{ signingIn ? "Signing in..." : "Sign in" }}
        </button>
      </form>
    </div>

    <p class="ru-login__footer ru-mono">v{{ fleet.health?.version ?? "0.1.0" }}</p>
  </main>
</template>

<style scoped>
.ru-login {
  min-height: 100vh;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--space-4);
  padding: var(--space-6);
  background: var(--color-canvas);
}

.ru-login__card {
  width: 100%;
  max-width: 400px;
  padding: var(--space-6);
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
  border-top: 3px solid var(--color-brand-primary);
}

.ru-login__brand {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.ru-brand-mark {
  width: 14px;
  height: 14px;
  background: var(--color-brand-primary);
  border-radius: var(--radius-sm);
  flex-shrink: 0;
}

.ru-brand-text {
  font-size: 14px;
  font-weight: 700;
  letter-spacing: 0.08em;
  color: var(--color-text-primary);
}

.ru-login__title {
  margin: 0;
  font-size: 24px;
  line-height: 32px;
  font-weight: 700;
  color: var(--color-text-primary);
}

.ru-login__subtitle {
  margin: 0;
  font-size: 14px;
  line-height: 20px;
  color: var(--color-text-secondary);
}

.ru-login__form {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-login__submit {
  width: 100%;
}

.ru-login__footer {
  font-size: 11px;
  color: var(--color-text-muted);
}
</style>
