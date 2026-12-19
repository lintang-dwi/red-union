<script setup lang="ts">
import { computed, watch } from "vue";
import { RouterView, useRoute, useRouter } from "vue-router";
import AppShell from "@/components/layout/AppShell.vue";
import { useFleetStore } from "@/stores/fleet";

const route = useRoute();
const router = useRouter();
const fleet = useFleetStore();

// Public routes (login) render standalone without the app shell.
const isPublicRoute = computed(() => route.meta.public === true);

// If the session is invalidated (expired token, 401, sign out), return to login.
watch(
  () => fleet.authToken,
  (token) => {
    if (!token && !isPublicRoute.value) {
      void router.push({ name: "login", query: { redirect: route.fullPath } });
    }
  },
);
</script>

<template>
  <RouterView v-if="isPublicRoute" />
  <AppShell v-else>
    <RouterView />
  </AppShell>
</template>
