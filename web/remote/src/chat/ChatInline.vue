<script setup lang="ts">
import { inlineOf } from "#app/chat/inline.ts";
import { computed } from "vue";

/** Text of the Mac as text nodes, with its https addresses as links. */
const { text } = defineProps<{ text: string }>();
const parts = computed(() => inlineOf(text));
</script>

<template>
  <template v-for="(part, at) in parts" :key="at">
    <a
      v-if="part.kind === 'link'"
      class="chat-link"
      dir="ltr"
      :href="part.text"
      target="_blank"
      rel="noopener noreferrer"
    >
      {{ part.text }}
    </a>
    <strong v-else-if="part.kind === 'bold'">{{ part.text }}</strong>
    <code v-else-if="part.kind === 'code'" class="chat-code">{{ part.text }}</code>
    <template v-else>{{ part.text }}</template>
  </template>
</template>
