<script setup lang="ts">
import { RouterLink } from "vue-router";

defineProps<{
  title: string;
  phase: string;
  summary: string;
}>();
</script>

<template>
  <section class="ru-page">
    <header>
      <h1 class="ru-page-title">{{ title }}</h1>
      <p class="ru-page-subtitle">{{ summary }}</p>
    </header>

    <div class="ru-state-box">
      <p class="ru-state-box__title">Scheduled for {{ phase }}</p>
      <p class="ru-state-box__desc">
        This module is part of the Red Union roadmap and will be wired to typed Control Plane operations in {{ phase }}.
      </p>
      <div class="ru-state-box__action">
        <RouterLink to="/" class="ru-btn ru-btn--secondary">
          Return to Dashboard
        </RouterLink>
      </div>
    </div>
  </section>
</template>

<style scoped>
.ru-page {
  display: flex;
  flex-direction: column;
  gap: var(--space-5);
}

.ru-state-box__action {
  margin-top: var(--space-4);
}
</style>
