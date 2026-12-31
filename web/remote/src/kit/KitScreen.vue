<script setup lang="ts">
import { kNavbar, kPage } from "konsta/vue";

defineProps<{ title: string }>();
</script>

<template>
  <k-page>
    <k-navbar :title="title" />
    <slot />
  </k-page>
</template>
