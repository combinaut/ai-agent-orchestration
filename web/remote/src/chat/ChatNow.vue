<script setup lang="ts">
import { bandOf, isWorking, SIGNS, stateOf } from "#app/agents/words.ts";
import KitMark from "#app/kit/KitMark.vue";
import KitWork from "#app/kit/KitWork.vue";
import type { Chat } from "#app/live/Chat.ts";
import { needsNotice, type Pause } from "#app/live/pause.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import { kPreloader } from "konsta/vue";
import { computed } from "vue";

/** What the agent does now, or why the page cannot tell. */
const { chat, row, gone, pause } = defineProps<{
  chat: Chat;
  row: AgentRow;
  gone?: string;
  pause?: Pause;
}>();

const isNow = computed(
  () => chat.isNow.value && !chat.isLoading.value && !chat.isQuiet.value && !pause && !gone,
);
const state = computed(() => stateOf(row.state));
/** The page still waits for its first words or for a new stream. */
const isWaiting = computed(
  () => !gone && !chat.isQuiet.value && !(pause ? needsNotice(pause) : chat.trouble.value),
);
const isFirst = computed(() => isWaiting.value && !chat.talk.value?.items.length);
const why = computed(() => {
  const known = gone ?? pause?.text;

  if (known) {
    return known;
  }

  if (chat.trouble.value) {
    return chat.trouble.value.text;
  }

  if (chat.isQuiet.value) {
    return "No messages have come yet.";
  }

  return chat.isLoading.value ? "Loading…" : "Connecting…";
});
</script>

<template>
  <div class="chat-now" :class="{ 'chat-now-first': isFirst }">
    <p class="chat-now-line" role="status">
      <template v-if="isNow">
        <kit-work v-if="isWorking(row)" :band="bandOf(row)" />
        <kit-mark v-else :sign="SIGNS[state.dot]" />
        <span class="chat-now-text">{{ chat.status.value || state.label }}</span>
      </template>
      <template v-else-if="isWaiting">
        <k-preloader class="chat-wait" aria-hidden="true" />
        <!-- LiveState says the words of a pause. -->
        <span v-if="!pause" class="sr-only">{{ why }}</span>
      </template>
      <span v-else>{{ why }}</span>
    </p>
    <button
      v-if="(chat.trouble.value?.isOver || chat.isQuiet.value) && !pause && !gone"
      type="button"
      class="kit-link min-h-11 min-w-11"
      @click="chat.tryAgain()"
    >
      Try again
    </button>
  </div>
</template>
