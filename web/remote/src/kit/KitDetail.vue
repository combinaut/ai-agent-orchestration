<script setup lang="ts">
import { kPage } from "konsta/vue";

defineProps<{ title: string }>();
</script>

<template>
  <k-page>
    <h2 class="pt-safe-6 px-safe-4 pb-1 text-xl font-bold wrap-anywhere">{{ title }}</h2>
    <slot />
  </k-page>
</template>
