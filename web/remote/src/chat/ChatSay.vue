<script setup lang="ts">
import ChatField from "#app/chat/ChatField.vue";
import { CANNOT_SEND, type Outbox } from "#app/chat/outbox.ts";
import { useKeyboard } from "#app/chat/useKeyboard.ts";
import KitIcon from "#app/kit/KitIcon.vue";
import { computed, useId, watch } from "vue";

/** The message box of one agent. */
const { outbox, seat, name, after, gone, unreachable } = defineProps<{
  outbox: Outbox;
  seat: string;
  name: string;
  /** The last item of the conversation. */
  after?: string;
  /** Words can wait in the field, but nobody can get them. */
  gone?: boolean;
  /** The Mac cannot bring messages to this agent. */
  unreachable?: boolean;
}>();
const emit = defineEmits<{ sent: [] }>();

const noticeId = useId();
const text = computed({
  get: () => outbox.draftOf(seat),
  set: (words) => outbox.write(seat, words),
});
const notice = computed(() => {
  if (unreachable) {
    return CANNOT_SEND;
  }

  return (
    outbox.notices.value[seat] ??
    (outbox.isFull.value ? "This device cannot store your words · A reload loses them" : undefined)
  );
});
const { fit } = useKeyboard();
// WebKit reports no blur for a field that leaves the page.
watch(() => unreachable, fit, { flush: "post" });

async function send() {
  if (!gone && (await outbox.send(seat, after))) {
    emit("sent");
  }
}
</script>

<template>
  <form class="chat-say" :class="{ 'chat-say-off': unreachable }" @submit.prevent="send">
    <p
      :id="noticeId"
      class="chat-say-notice"
      :class="{ 'chat-say-calm': notice === CANNOT_SEND }"
      role="status"
    >
      {{ notice }}
    </p>
    <div class="chat-say-box kit-glass">
      <chat-field
        v-model="text"
        :label="`Message to ${name}`"
        :described-by="noticeId"
        :away="unreachable"
        @send="send"
        @left="fit"
      />
      <span v-if="unreachable" class="chat-say-send" />
      <button
        v-else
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
