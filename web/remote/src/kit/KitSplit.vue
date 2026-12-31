<script setup lang="ts">
import { useWide } from "#app/kit/useWide.ts";

defineProps<{ label: string; detailLabel: string; pushed?: boolean }>();
const wide = useWide();
</script>

<template>
  <div class="kit-split grid h-full min-[700px]:grid-cols-[minmax(280px,390px)_minmax(0,1fr)]">
    <div
      class="kit-split-left relative flex min-h-0 min-w-0 flex-col overflow-hidden min-[700px]:no-safe-areas-right"
    >
      <main
        tabindex="-1"
        class="kit-focus-target relative min-h-0 min-w-0 flex-1 overflow-clip"
        :aria-label="label"
      >
        <div
          class="kit-under relative isolate z-0 h-full"
          :class="{ 'kit-covered': pushed }"
          :inert="pushed"
        >
          <slot name="list" />
        </div>
        <slot name="push" />
      </main>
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
