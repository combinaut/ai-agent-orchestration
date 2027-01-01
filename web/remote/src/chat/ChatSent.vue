<script setup lang="ts">
import type { Message } from "#app/chat/draft.ts";
import { computed } from "vue";

/** A message from this phone and where it is now. */
const { message } = defineProps<{ message: Message }>();
const emit = defineEmits<{ again: [] }>();

const WHY = {
  ended: "Not sent · This agent has ended",
  signed_out: "Not sent · This phone was signed out",
  expired: "Not sent · Nobody read it for 24 hours",
};
const SENT = {
  busy: "Sent · waits until the agent is free",
  wake: "Sent",
  late: "Not read yet",
};

const words = computed(() => {
  const { state, waits, why } = message;

  switch (state) {
    case "sending":
      return "Sending…";
    case "sent":
      return SENT[waits ?? "wake"];
    case "read":
      return "Read";
    default:
      return why ? WHY[why] : "Not sent";
  }
});
const canRepeat = computed(() => message.state === "not_sent" || message.waits === "late");
</script>

<template>
  <div class="chat-sent">
    <p class="chat-mine chat-text">
      <span class="sr-only">You:</span>
      <span>{{ message.text }}</span>
    </p>
    <div class="chat-sent-line" :class="{ 'chat-sent-bad': message.state === 'not_sent' }">
      <span role="status">{{ words }}</span>
      <button
        v-if="canRepeat"
        type="button"
        class="kit-link min-h-11 min-w-11"
        @click="emit('again')"
      >
        Send again
      </button>
    </div>
  </div>
</template>
