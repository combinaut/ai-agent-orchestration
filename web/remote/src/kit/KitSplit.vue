<script setup lang="ts">
import { useWide } from "#app/kit/useWide.ts";

defineProps<{ label: string; detailLabel: string }>();
const wide = useWide();
</script>

<template>
  <div class="kit-split grid h-full min-[700px]:grid-cols-[minmax(280px,390px)_minmax(0,1fr)]">
    <div class="flex min-h-0 min-w-0 flex-col min-[700px]:no-safe-areas-right">
      <main class="relative min-h-0 flex-1" :aria-label="label"><slot name="list" /></main>
      <slot name="tabs" />
    </div>
    <section
      v-if="wide"
      class="kit-detail relative min-h-0 min-w-0 no-safe-areas-left"
      :aria-label="detailLabel"
    >
      <slot name="detail" />
    </section>
  </div>
</template>
