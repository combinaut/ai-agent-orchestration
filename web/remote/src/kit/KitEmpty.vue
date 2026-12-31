<script setup lang="ts">
import { kBlock } from "konsta/vue";

defineProps<{ title: string; text?: string }>();
</script>

<template>
  <k-block strong inset>
    <h2 class="font-semibold">{{ title }}</h2>
    <p v-if="text" class="kit-soft mt-1">{{ text }}</p>
  </k-block>
</template>
