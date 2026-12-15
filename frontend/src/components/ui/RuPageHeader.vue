<script setup lang="ts">
defineProps<{
  title: string;
  subtitle?: string;
}>();
</script>

<template>
  <header>
    <h1 class="ru-page-title">{{ title }}</h1>
    <p v-if="subtitle" class="ru-page-subtitle">{{ subtitle }}</p>
  </header>
</template>
