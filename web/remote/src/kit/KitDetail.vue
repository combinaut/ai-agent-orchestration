<script setup lang="ts">
import { kPage } from "konsta/vue";

defineProps<{ title: string }>();
</script>

<template>
  <k-page>
    <h2 class="px-4 pt-6 pb-1 text-xl font-bold wrap-anywhere">{{ title }}</h2>
    <slot />
  </k-page>
</template>
