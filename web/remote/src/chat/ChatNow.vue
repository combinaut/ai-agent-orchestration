<script setup lang="ts">
import { bandOf, isWorking, SIGNS, stateOf } from "#app/agents/words.ts";
import KitMark from "#app/kit/KitMark.vue";
import KitWork from "#app/kit/KitWork.vue";
import type { Chat } from "#app/live/Chat.ts";
import type { Pause } from "#app/live/pause.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import { computed } from "vue";

/** What the agent does now, or why the page cannot tell. */
const { chat, row, gone, pause } = defineProps<{
  chat: Chat;
  row: AgentRow;
  gone?: string;
  pause?: Pause;
}>();

const isNow = computed(() => chat.isNow.value && !chat.isLoading.value && !pause && !gone);
const state = computed(() => stateOf(row.state));
const why = computed(() => {
  const known = gone ?? pause?.text;

  if (known) {
    return known;
  }

  const isKnown = chat.talk.value && !chat.isLoading.value;

  return chat.trouble.value?.text ?? (isKnown ? "Connecting…" : "Loading…");
});
</script>

<template>
  <div class="chat-now">
    <p class="chat-now-line" role="status">
      <template v-if="isNow">
        <kit-work v-if="isWorking(row)" :band="bandOf(row)" />
        <kit-mark v-else :sign="SIGNS[state.dot]" />
        <span class="chat-now-text">{{ chat.status.value || state.label }}</span>
      </template>
      <span v-else>{{ why }}</span>
    </p>
    <button
      v-if="chat.trouble.value?.isOver && !pause && !gone"
      type="button"
      class="kit-link min-h-11 min-w-11"
      @click="chat.again()"
    >
      Try again
    </button>
  </div>
</template>
