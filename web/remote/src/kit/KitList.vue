<script setup lang="ts">
import { kBlockTitle, kList } from "konsta/vue";

defineProps<{ title: string }>();
</script>

<template>
  <k-block-title component="h2">{{ title }}</k-block-title>
  <k-list strong inset><slot /></k-list>
</template>
