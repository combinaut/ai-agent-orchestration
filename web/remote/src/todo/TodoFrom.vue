<script setup lang="ts">
import { fromText } from "#app/todo/words.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";

/** Who asks for what, and since when. A row shows the time beside its arrow. */
defineProps<{ item: TodoItem; band?: number; stale?: boolean; inRow?: boolean }>();
</script>

<template>
  <span class="todo-from">
    <span v-if="band !== undefined" class="kit-dot" :class="`band-${band}`" />
    <span class="min-w-0 wrap-anywhere">{{ fromText(item) }}</span>
    <span v-if="item.age && !inRow" class="todo-age">{{ item.age }}</span>
  </span>
</template>
