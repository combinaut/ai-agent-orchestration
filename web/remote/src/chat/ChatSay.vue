<script setup lang="ts">
import ChatField from "#app/chat/ChatField.vue";
import type { Outbox } from "#app/chat/outbox.ts";
import { useKeyboard } from "#app/chat/useKeyboard.ts";
import KitIcon from "#app/kit/KitIcon.vue";
import { computed, useId } from "vue";

/** The message box of one agent. */
const { outbox, agent, name, after, gone } = defineProps<{
  outbox: Outbox;
  agent: string;
  name: string;
  /** The last item of the conversation. */
  after?: string;
  /** Words can wait in the field, but nobody can get them. */
  gone?: boolean;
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
  if (!gone && outbox.send(agent, after)) {
    emit("sent");
  }
}
</script>

<template>
  <form class="chat-say" @submit.prevent="send">
    <p :id="noticeId" class="chat-say-notice" role="status">{{ notice }}</p>
    <div class="chat-say-box kit-glass">
      <chat-field
        v-model="text"
        :label="`Message to ${name}`"
        :described-by="noticeId"
        @send="send"
        @left="fit"
      />
      <button
        type="submit"
        class="chat-say-send"
        aria-label="Send"
        :disabled="gone || text.trim() === ''"
        @pointerdown.prevent
      >
        <kit-icon name="up" />
      </button>
    </div>
  </form>
</template>
