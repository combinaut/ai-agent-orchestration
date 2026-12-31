<script setup lang="ts">
import { tabHere } from "#app/address.ts";
import KitShape from "#app/kit/KitShape.vue";

defineProps<{ text?: string }>();
const kind = tabHere();
</script>

<template>
  <div class="kit-shape-page"><kit-shape :kind="kind" :text="text" /></div>
</template>
