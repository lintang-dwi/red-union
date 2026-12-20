<script setup lang="ts">
defineProps<{
  title: string;
  subtitle?: string;
}>();
</script>

<template>
  <header class="ru-page__header">
    <div class="ru-page__heading">
      <h1 class="ru-page-title">
        {{ title }}<span class="ru-title-dot" aria-hidden="true">.</span>
      </h1>
      <p v-if="subtitle" class="ru-page-subtitle">{{ subtitle }}</p>
    </div>
    <div v-if="$slots.default" class="ru-page__actions">
      <slot />
    </div>
  </header>
</template>
