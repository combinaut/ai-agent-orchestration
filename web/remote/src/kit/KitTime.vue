<script setup lang="ts">
import { timeText } from "#app/kit/time.ts";

defineProps<{ utc: number }>();
</script>

<template>
  <time :datetime="new Date(utc * 1000).toISOString()">{{ timeText(utc) }}</time>
</template>
