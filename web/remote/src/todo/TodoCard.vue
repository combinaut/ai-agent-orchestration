<script setup lang="ts">
import TodoBody from "#app/todo/TodoBody.vue";
import TodoFrom from "#app/todo/TodoFrom.vue";
import type { PrItem } from "#app/types/PrItem.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";

/** The open card of the item that comes next. */
defineProps<{
  item: TodoItem;
  band?: number;
  pr?: PrItem;
  selected?: boolean;
  stale?: boolean;
}>();
const emit = defineEmits<{ pick: [] }>();
</script>

<template>
  <div class="kit-row todo-card" :class="{ 'kit-stale': stale }" role="group" aria-label="Next">
    <button type="button" :aria-current="selected ? 'true' : undefined" @click="emit('pick')">
      <todo-from :item="item" :band="band" :stale="stale" />
      <span class="todo-title">{{ item.title }}</span>
    </button>
    <todo-body :item="item" :pr="pr" />
  </div>
</template>
