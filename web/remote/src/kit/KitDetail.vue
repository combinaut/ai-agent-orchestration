<script setup lang="ts">
import { kPage } from "konsta/vue";

defineProps<{ title: string }>();
</script>

<template>
  <k-page>
    <div v-if="$slots.above" class="pt-safe-6 px-safe-4"><slot name="above" /></div>
    <h2
      class="px-safe-4 pb-1 text-xl font-bold wrap-anywhere"
      :class="$slots.above ? 'pt-1.5' : 'pt-safe-6'"
    >
      {{ title }}
    </h2>
    <slot />
  </k-page>
</template>
