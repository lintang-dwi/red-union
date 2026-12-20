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

onMounted(async () => {
  try {
    const status = await controlPlaneApi.getSetupStatus();
    needsSetup.value = Boolean(status.needs_setup);
    fleet.needsSetup = needsSetup.value;
  } catch {
    needsSetup.value = false;
  }
});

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
  <main v-else class="ru-auth-page">
    <div class="ru-auth-frame">
      <section class="ru-auth-showcase" aria-hidden="true">
        <div class="ru-auth-brand">
          <div class="ru-brand-emblem">
            <svg viewBox="0 0 20 20" width="18" height="18" fill="none">
              <rect x="2" y="2" width="7" height="7" rx="1.5" fill="currentColor" />
              <rect x="11" y="2" width="7" height="7" rx="1.5" fill="currentColor" fill-opacity="0.55" />
              <rect x="2" y="11" width="16" height="7" rx="1.5" fill="currentColor" />
            </svg>
          </div>
          <span class="ru-brand-text">RED UNION</span>
        </div>

        <h2 class="ru-auth-hero">
          Zero-shell multi-server control<span class="ru-title-dot">.</span>
        </h2>
        <p class="ru-auth-lead">
          Lightweight Rust Control Plane for Master-local hosting and remote RUAP Agent nodes.
        </p>

        <ul class="ru-auth-pillars">
          <li>Typed, allowlisted operations</li>
          <li>Per-site Linux &amp; PHP-FPM isolation</li>
          <li>Hash-chained append-only audit trail</li>
        </ul>

        <div class="ru-auth-version ru-mono">Control Plane v{{ fleet.health?.version ?? "0.1.0" }}</div>
      </section>

      <section class="ru-surface ru-auth-card">
        <h1 class="ru-page-title">Sign in<span class="ru-title-dot">.</span></h1>
        <p class="ru-page-subtitle">
          Authenticate with your Control Plane account (Admin, Operator, or Viewer).
        </p>

        <div v-if="authError" class="ru-alert" role="alert">{{ authError }}</div>

        <form class="ru-auth-form" @submit.prevent="submitLogin">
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
          <button type="submit" class="ru-btn ru-btn--primary ru-auth-submit" :disabled="signingIn">
            {{ signingIn ? "Signing in..." : "Sign in" }}
          </button>
        </form>
      </section>
    </div>
  </main>
</template>

<style scoped>
.ru-auth-page {
  min-height: 100vh;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--space-6);
  background: var(--color-shell-bg);
}

.ru-auth-frame {
  width: 100%;
  max-width: 860px;
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--space-4);
  align-items: stretch;
}

.ru-auth-showcase {
  padding: var(--space-6);
  border-radius: var(--radius-lg);
  background: var(--color-canvas);
  border: 1px solid var(--color-border);
  border-top: 3px solid var(--color-brand-primary);
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
}

.ru-auth-brand {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.ru-brand-emblem {
  width: 34px;
  height: 34px;
  border-radius: var(--radius-md);
  background: var(--color-brand-primary);
  color: var(--color-on-brand);
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.ru-brand-text {
  font-size: 15px;
  font-weight: 800;
  letter-spacing: 0.08em;
  color: var(--color-text-primary);
}

.ru-auth-hero {
  margin: var(--space-2) 0 0;
  font-size: 26px;
  line-height: 1.15;
  font-weight: 700;
  letter-spacing: -0.02em;
  color: var(--color-text-primary);
}

.ru-auth-lead {
  margin: 0;
  font-size: 14px;
  line-height: 20px;
  color: var(--color-text-secondary);
}

.ru-auth-pillars {
  margin: 0;
  padding-left: var(--space-4);
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  font-size: 13px;
  color: var(--color-text-secondary);
}

.ru-auth-pillars li::marker {
  color: var(--color-brand-primary);
}

.ru-auth-version {
  margin-top: auto;
  font-size: 12px;
  color: var(--color-text-muted);
}

.ru-auth-card {
  padding: var(--space-6);
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: var(--space-4);
  border-top: 3px solid var(--color-brand-primary);
}

.ru-auth-form {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
}

.ru-auth-submit {
  width: 100%;
  margin-top: var(--space-2);
  min-height: 40px;
}

@media (max-width: 767px) {
  .ru-auth-frame {
    grid-template-columns: 1fr;
  }

  .ru-auth-showcase {
    display: none;
  }
}
</style>
