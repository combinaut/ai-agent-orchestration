<script setup lang="ts">
import ChatParts from "#app/chat/ChatParts.vue";
import { proseOf } from "#app/chat/prose.ts";
import { computed } from "vue";

const { text } = defineProps<{ text: string }>();
const parts = computed(() => proseOf(text));
</script>

<template>
  <chat-parts :parts="parts" />
</template>
