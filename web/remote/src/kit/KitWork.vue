<script setup lang="ts">
/** Three bars that move while an agent works, in the colour of its group. */
defineProps<{ band: number }>();
</script>

<template>
  <span class="kit-work" :class="`band-${band}`" aria-hidden="true">
    <i />
    <i />
    <i />
  </span>
</template>
