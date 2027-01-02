<script setup lang="ts">
import type { Item } from "#app/chat/upload.ts";
import type { Uploads } from "#app/chat/Uploads.ts";
import ChatPhoto from "#app/chat/ChatPhoto.vue";

const { items, uploads } = defineProps<{ items: Item[]; uploads?: Uploads }>();
const emit = defineEmits<{ remove: [item: Item]; retry: [item: Item] }>();
function size(bytes: number) {
  if (bytes < 1024) {
    return bytes + " B";
  }
  return bytes < 1048576
    ? Math.ceil(bytes / 1024) + " KB"
    : Number((bytes / 1048576).toFixed(1)) + " MB";
}
</script>
<template>
  <span class="chat-strip">
    <span v-for="item in items" :key="item.id" class="chat-item">
      <chat-photo :id="item.id" />
      <span class="min-w-0 flex-1">
        <strong class="block truncate" dir="auto">{{ item.name }}</strong>
        <span class="text-(--kit-soft)">
          {{ size(item.size) }}{{ item.video ? " · Video" : "" }}
        </span>
        <template v-if="uploads">
          <span class="block" role="status">{{ item.issue || uploads.label(item) }}</span>
          <progress :aria-label="item.name" :value="uploads.percent(item)" max="100" />
          <button
            v-if="item.issue"
            type="button"
            class="kit-link min-h-11"
            @click="emit('retry', item)"
          >
            {{ item.pick ? "Pick again" : "Retry" }}
          </button>
        </template>
      </span>
      <button
        v-if="uploads"
        class="chat-remove"
        type="button"
        :aria-label="'Remove ' + item.name"
        @click="emit('remove', item)"
      >
        ×
      </button>
    </span>
  </span>
</template>
