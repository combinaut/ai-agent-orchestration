<script setup lang="ts">
import ChatInline from "#app/chat/ChatInline.vue";
import { visible } from "#app/chat/inline.ts";
import { proseOf } from "#app/chat/prose.ts";
import { computed } from "vue";

const { text } = defineProps<{ text: string }>();
const parts = computed(() => proseOf(text));
const DEEPEST_INDENT = 3;
const nestingOf = (depth = 0) =>
  depth > 0 ? { class: "chat-nested", style: { "--depth": Math.min(depth, DEEPEST_INDENT) } } : {};
</script>

<template>
  <template v-for="(part, at) in parts" :key="at">
    <pre v-if="part.kind === 'code'" class="chat-pre kit-sideways" tabindex="0">{{
      visible(part.text)
    }}</pre>
    <ul
      v-else-if="part.kind === 'bullets'"
      class="chat-list list-disc"
      v-bind="nestingOf(part.depth)"
    >
      <li v-for="(line, row) in part.lines" :key="row"><chat-inline :text="line" /></li>
    </ul>
    <ol
      v-else-if="part.kind === 'numbers'"
      class="chat-list list-decimal"
      :start="part.start"
      v-bind="nestingOf(part.depth)"
    >
      <li v-for="(line, row) in part.lines" :key="row"><chat-inline :text="line" /></li>
    </ol>
    <p v-else class="chat-text" :class="{ 'chat-heading': part.kind === 'heading' }">
      <chat-inline :text="part.text" />
    </p>
  </template>
</template>
