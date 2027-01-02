<script setup lang="ts">
import { eventsText, messageOf } from "#app/chat/blocks.ts";
import ChatFold from "#app/chat/ChatFold.vue";
import type { ChatItem } from "#app/types/ChatItem.ts";
import { computed } from "vue";

/** Messages of machines behind one quiet line. */
const { events } = defineProps<{ events: ChatItem[]; open: boolean }>();
const emit = defineEmits<{ fold: [] }>();
const messages = computed(() =>
  events.map((event) => ({ id: event.id, message: messageOf(event) })),
);
</script>

<template>
  <chat-fold :item="events[0]?.id" :open="open" @fold="emit('fold')">
    <template #line>
      <span class="chat-fold-text">{{ eventsText(events, open) }}</span>
    </template>
    <div v-for="{ id, message } in messages" :key="id" class="chat-event" :data-item="id">
      <p class="chat-event-title">{{ message.title }}</p>
      <p v-if="message.body" class="chat-event-body">{{ message.body }}</p>
    </div>
  </chat-fold>
</template>
