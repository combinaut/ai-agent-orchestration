<script setup lang="ts">
import { kPage } from "konsta/vue";

defineProps<{
  title: string;
  /** The title is a whole text to read. */
  reading?: boolean;
}>();
</script>

<template>
  <k-page>
    <div class="kit-detail-head">
      <div v-if="$slots.above" class="pt-safe-6 px-safe-4"><slot name="above" /></div>
      <div v-if="$slots.end" class="kit-detail-end"><slot name="end" /></div>
      <h2
        class="px-safe-4 pb-1 wrap-anywhere"
        :class="[
          $slots.above ? 'pt-1.5' : 'pt-safe-6',
          reading ? 'text-base' : 'text-xl font-bold',
        ]"
      >
        {{ title }}
      </h2>
    </div>
    <slot />
  </k-page>
</template>
