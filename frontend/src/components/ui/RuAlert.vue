<script setup lang="ts">
defineProps<{
  variant: "success" | "error";
  message: string | null;
}>();
</script>

<template>
  <div
    v-if="message"
    :class="variant === 'success' ? 'ru-surface ru-feedback' : 'ru-alert'"
    :role="variant === 'success' ? 'status' : 'alert'"
  >
    {{ message }}
  </div>
</template>
