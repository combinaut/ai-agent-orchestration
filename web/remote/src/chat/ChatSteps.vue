<script setup lang="ts">
import { diffLines, stepsText } from "#app/chat/blocks.ts";
import { visible } from "#app/chat/prose.ts";
import type { ChatItem } from "#app/types/ChatItem.ts";
import { computed, useId } from "vue";

/** A run of work steps behind one quiet line. */
const { steps } = defineProps<{ steps: ChatItem[]; open: boolean }>();
const emit = defineEmits<{ fold: [] }>();
const id = useId();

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
  <div class="chat-steps">
    <button
      type="button"
      class="chat-fold"
      :aria-expanded="open"
      :aria-controls="open ? id : undefined"
      :data-item="steps[0]?.id"
      data-fold
      @click="emit('fold')"
    >
      <span>{{ stepsText(steps) }}</span>
      <template v-if="changed.added + changed.cut > 0">
        <span class="chat-add" aria-hidden="true">+{{ changed.added }}</span>
        <span class="chat-cut" aria-hidden="true">−{{ changed.cut }}</span>
        <span class="sr-only">
          {{ changed.added }} lines added, {{ changed.cut }} lines removed
        </span>
      </template>
    </button>
    <div v-if="open" :id="id">
      <pre
        v-for="step in steps"
        :key="step.id"
        class="chat-pre kit-sideways"
        :class="`chat-${step.kind.toLowerCase()}`"
        role="group"
        :aria-label="nameOf(step)"
        tabindex="0"
        :data-item="step.id"
      ><template v-if="step.kind === 'Diff'"><span v-for="(line, at) in diffLines(visible(step.text))" :key="at" class="chat-line" :class="`chat-${line.tone}`">{{ line.text }}</span></template><template v-else>{{ visible(step.text) }}</template></pre>
    </div>
  </div>
</template>
