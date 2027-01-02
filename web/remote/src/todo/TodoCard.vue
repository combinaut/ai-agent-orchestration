<script setup lang="ts">
import type { Todo } from "#app/todo/Todo.ts";
import TodoActions from "#app/todo/TodoActions.vue";
import TodoFrom from "#app/todo/TodoFrom.vue";
import type { TodoItem } from "#app/types/TodoItem.ts";

/** The open card of the active question or merge that comes next. */
defineProps<{
  item: TodoItem;
  todo?: Todo;
  band?: number;
  selected?: boolean;
  stale?: boolean;
}>();
const emit = defineEmits<{ pick: [] }>();
</script>

<template>
  <div class="kit-row todo-card" :class="{ 'kit-stale': stale }" role="group" aria-label="Next">
    <button
      type="button"
      class="todo-card-head"
      :aria-current="selected ? 'true' : undefined"
      @click="emit('pick')"
    >
      <todo-from :item="item" :band="band" :stale="stale" />
      <span class="todo-title">{{ item.title }}</span>
      <span v-if="item.answer?.why" class="todo-why">{{ item.answer.why }}</span>
    </button>
    <todo-actions
      :key="JSON.stringify([item.id, item.answer?.version])"
      :item="item"
      :todo="todo"
      :stale="stale"
    />
  </div>
</template>
