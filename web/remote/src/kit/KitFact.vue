<script setup lang="ts">
defineProps<{ label: string }>();
</script>

<template>
  <div class="kit-fact">
    <dt class="kit-soft">{{ label }}</dt>
    <dd class="min-w-0 wrap-anywhere"><slot /></dd>
  </div>
</template>
