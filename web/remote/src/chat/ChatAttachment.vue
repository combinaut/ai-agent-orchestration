<script setup lang="ts">
import { visible } from "#app/chat/inline.ts";
import KitIcon from "#app/kit/KitIcon.vue";
import type { ChatItem } from "#app/types/ChatItem.ts";

defineProps<{ item: ChatItem; count: number }>();
</script>

<template>
  <span
    v-if="item.attachment === 'Picture'"
    class="chat-attachment"
    role="img"
    :aria-label="count === 1 ? 'Picture' : count + ' pictures'"
  >
    <kit-icon v-for="index in count" :key="index" name="picture" />
  </span>
  <span v-else class="chat-attachment">
    <span role="img" aria-label="File"><kit-icon name="file" /></span>
    <span v-if="item.text" class="min-w-0 grow basis-[6ch] wrap-anywhere whitespace-pre-wrap">
      {{ visible(item.text) }}
    </span>
  </span>
</template>
