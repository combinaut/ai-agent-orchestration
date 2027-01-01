<script setup lang="ts">
import type { Outbox } from "#app/chat/outbox.ts";
import { useKeyboard } from "#app/chat/useKeyboard.ts";
import KitIcon from "#app/kit/KitIcon.vue";
import { computed, useId } from "vue";

/** The message box of one agent. */
const { outbox, agent, name, after } = defineProps<{
  outbox: Outbox;
  agent: string;
  name: string;
  /** The last item of the conversation. */
  after?: string;
}>();
const emit = defineEmits<{ sent: [] }>();

const noticeId = useId();
const text = computed({
  get: () => outbox.draftOf(agent),
  set: (words) => outbox.write(agent, words),
});
const notice = computed(() => outbox.notices.value[agent]);
const { fit } = useKeyboard();

function send() {
  if (outbox.send(agent, after)) {
    emit("sent");
  }
}

function onKey(event: KeyboardEvent) {
  if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && !event.isComposing) {
    event.preventDefault();
    send();
  }
}
</script>

<template>
  <form class="chat-say" @submit.prevent="send">
    <p :id="noticeId" class="chat-say-notice" role="status">{{ notice }}</p>
    <div class="chat-say-box kit-glass">
      <div class="chat-say-field">
        <!-- The copy of the words gives the field its height. -->
        <span class="chat-say-copy" aria-hidden="true">{{ `${text}\u200B` }}</span>
        <textarea
          v-model="text"
          rows="1"
          placeholder="Message…"
          :aria-label="`Message to ${name}`"
          :aria-describedby="noticeId"
          @keydown="onKey"
          @blur="fit"
        />
      </div>
      <button
        type="submit"
        class="chat-say-send"
        aria-label="Send"
        :disabled="text.trim() === ''"
        @pointerdown.prevent
      >
        <kit-icon name="up" />
      </button>
    </div>
  </form>
</template>
