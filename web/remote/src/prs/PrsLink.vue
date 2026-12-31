<script setup lang="ts">
import KitIcon from "#app/kit/KitIcon.vue";

defineProps<{ url: string }>();
</script>

<template>
  <a class="prs-link" :href="url" target="_blank" rel="noopener noreferrer">
    <kit-icon name="out" />
    Open on GitHub
  </a>
</template>
