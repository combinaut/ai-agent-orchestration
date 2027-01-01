<script setup lang="ts">
import { type IconName, icons } from "#app/kit/icons.ts";

defineProps<{ name: IconName }>();
</script>

<template>
  <svg
    class="size-6 fill-none stroke-current stroke-[1.8] [stroke-linecap:round] [stroke-linejoin:round]"
    viewBox="0 0 24 24"
    aria-hidden="true"
  >
    <path :d="icons[name]" />
  </svg>
</template>
