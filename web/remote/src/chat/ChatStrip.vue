<script setup lang="ts">
import type { Item } from "#app/chat/upload.ts";
import type { Uploads } from "#app/chat/Uploads.ts";
import { ref, watchEffect } from "vue";
import KitIcon from "#app/kit/KitIcon.vue";
import { photos } from "#app/chat/photos.ts";
import ChatPhoto from "#app/chat/ChatPhoto.vue";

const { items, uploads } = defineProps<{ items: Item[]; uploads?: Uploads }>();
const emit = defineEmits<{ remove: [item: Item]; retry: [item: Item] }>();
const now = ref(Date.now());
const wait = (item: Item) => Math.max(0, Math.ceil(((item.until ?? 0) - now.value) / 1000));
watchEffect((cleanup) => {
  now.value = Date.now();
  if (uploads && items.some((item) => wait(item) > 0)) {
    const timer = setTimeout(() => (now.value = Date.now()), 1000);
    cleanup(() => clearTimeout(timer));
  }
});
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
    <span
      v-for="item in items"
      :key="item.id"
      class="chat-item"
      :class="{ 'chat-thumbnail': item.ready && photos.has(item.id) }"
    >
      <span v-if="photos.has(item.id)" class="sr-only">{{ item.name }}</span>
      <chat-photo :id="item.id" />
      <kit-icon v-if="!photos.has(item.id)" name="Files" class="shrink-0 text-(--kit-key)" />
      <span v-if="!item.ready || !photos.has(item.id)" class="min-w-0 flex-1">
        <strong class="line-clamp-2" dir="auto">{{ item.name }}</strong>
        <span class="text-(--kit-soft)">
          {{ size(item.size) }}{{ item.video ? " · Video" : "" }}
        </span>
        <template v-if="uploads && !item.ready">
          <span class="block" role="status">
            {{ item.issue || uploads.label(item) }}
            <template v-if="wait(item)">· Wait {{ wait(item) }} s</template>
          </span>
          <progress
            v-if="!item.issue"
            :aria-label="item.name"
            :value="uploads.percent(item)"
            max="100"
          />
          <button
            v-if="item.issue"
            :disabled="wait(item) > 0"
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
