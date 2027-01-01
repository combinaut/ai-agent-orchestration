<script setup lang="ts">
import { diffLines, linesOf, stepsText } from "#app/chat/blocks.ts";
import ChatAttachment from "#app/chat/ChatAttachment.vue";
import ChatFold from "#app/chat/ChatFold.vue";
import { visible } from "#app/chat/inline.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import { computed } from "vue";

/** A run of work steps behind one quiet line. */
const { steps } = defineProps<{ steps: ChatItem[]; open: boolean }>();
const emit = defineEmits<{ fold: [] }>();

const NAMES = { Command: "Command", Output: "Output", Diff: "Changes" };
const nameOf = ({ kind }: ChatItem) => (kind in NAMES ? NAMES[kind as keyof typeof NAMES] : "");
const changed = computed(() => {
  const lines = steps
    .filter(({ kind }) => kind === "Diff")
    .flatMap(({ text }) => diffLines(text).map(({ tone }) => tone));

  return {
    added: lines.filter((tone) => tone === "add").length,
    cut: lines.filter((tone) => tone === "cut").length,
  };
});
</script>

<template>
  <chat-fold :item="steps[0]?.id" :open="open" @fold="emit('fold')">
    <template #line>
      <span>{{ stepsText(steps) }}</span>
      <template v-if="changed.added + changed.cut > 0">
        <span class="chat-add" aria-hidden="true">+{{ changed.added }}</span>
        <span class="chat-cut" aria-hidden="true">−{{ changed.cut }}</span>
        <span class="sr-only">
          {{ changed.added }} lines added, {{ changed.cut }} lines removed
        </span>
      </template>
    </template>
    <pre
      v-for="{ item: step, count } in linesOf(steps)"
      :key="step.id"
      class="chat-pre kit-sideways"
      :class="`chat-${step.kind.toLowerCase()}`"
      role="group"
      :aria-label="nameOf(step)"
      tabindex="0"
      :data-item="step.id"
    ><chat-attachment v-if="step.attachment" :item="step" :count="count" /><template v-else-if="step.kind === 'Diff'"><span v-for="(line, at) in diffLines(visible(step.text))" :key="at" class="chat-line" :class="`chat-${line.tone}`">{{ line.text }}</span></template><template v-else>{{ visible(step.text) }}</template></pre>
  </chat-fold>
</template>
