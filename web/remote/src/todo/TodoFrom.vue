<script setup lang="ts">
import KitMark from "#app/kit/KitMark.vue";
import { fromText, noteOf, stuckSign } from "#app/todo/words.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";

/** Who asks for what, and since when. A row shows the time at its end. */
defineProps<{ item: TodoItem; band?: number; stale?: boolean; inRow?: boolean }>();
</script>

<template>
  <span class="todo-from">
    <kit-mark
      v-if="item.kind.kind === 'Stuck'"
      :sign="stale ? 'calm' : stuckSign(item.kind.data.reason)"
    />
    <span v-else-if="band !== undefined" class="kit-dot" :class="`band-${band}`" />
    <span class="min-w-0 wrap-anywhere">
      {{ [fromText(item), ...noteOf(item, inRow)].join(" · ") }}
    </span>
    <span v-if="item.age && !inRow" class="todo-age">{{ item.age }}</span>
  </span>
</template>
