<script setup lang="ts">
import { barTone } from "#app/machine/words.ts";
import type { LimitBar } from "#app/types/LimitBar.ts";

defineProps<{ bar: LimitBar | null }>();
</script>

<template>
  <progress
    v-if="bar"
    class="machine-bar"
    :class="barTone(bar.level)"
    :value="bar.pct"
    max="100"
    aria-hidden="true"
  />
</template>
