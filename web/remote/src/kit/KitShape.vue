<script setup lang="ts">
import { isCalm } from "#app/kit/spring.ts";
import { onBeforeUnmount, onUnmounted, useTemplateRef } from "vue";

type Kind = keyof typeof CARDS;

/** The rows in each card of a page; "next" is the open card of To do. */
const CARDS = {
  todo: ["next", 3],
  agents: [1, 3, 3],
  prs: [2, 3],
  more: [2],
  machine: [4, 3],
  safety: [2, 2],
} as const;

/** The grey shape of a page whose data is on its way. */
defineProps<{ kind: Kind; text?: string }>();
const shape = useTemplateRef<HTMLElement>("shape");
let page: Element | null | undefined;

onBeforeUnmount(() => {
  page = shape.value?.parentElement;
});
onUnmounted(() => {
  if (page?.isConnected && !isCalm()) {
    page.animate([{ opacity: 0.35 }, { opacity: 1 }], 280);
  }
});
</script>

<template>
  <div ref="shape">
    <p v-if="text" class="sr-only" role="status">{{ text }}</p>
    <div v-for="(rows, card) in CARDS[kind]" :key="card" class="kit-shape" aria-hidden="true">
      <div v-if="rows === 'next'" class="kit-shape-next">
        <i />
        <i />
        <i />
        <i />
      </div>
      <template v-else>
        <div v-for="row in rows" :key="row" class="kit-shape-row">
          <i />
          <i />
        </div>
      </template>
    </div>
  </div>
</template>
