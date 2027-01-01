<script setup lang="ts">
import { marks, type Sign } from "#app/kit/marks.ts";

defineProps<{ sign: Sign }>();
</script>

<template>
  <svg class="kit-mark" :class="`kit-mark-${sign}`" viewBox="0 0 20 20" aria-hidden="true">
    <circle cx="10" cy="10" :r="marks[sign].filled ? 9 : 7" />
    <path v-if="marks[sign].path" :d="marks[sign].path" />
  </svg>
</template>
