<script setup lang="ts">
import KitRow from "#app/kit/KitRow.vue";
import type { Todo } from "#app/todo/Todo.ts";
import { usePressGuard } from "#app/todo/usePressGuard.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";

const { todo } = defineProps<{
  item: TodoItem;
  todo?: Todo;
  band?: number;
  stale: boolean;
}>();
const guarding = usePressGuard();

function laterSub(item: TodoItem): string {
  if (!item.answer) {
    return "Waits for the architect";
  }

  if (todo?.pendingOf(item.id)) {
    return "Bringing back…";
  }

  return item.answer.not_before
    ? `From ${item.answer.not_before} · Tap to bring back`
    : "Tap to bring back";
}
</script>

<template>
  <kit-row
    :key="String(guarding)"
    class="todo-later"
    :class="{ 'todo-guarding': item.answer && guarding }"
    :title="item.title"
    :stale="stale"
    :disabled="guarding || stale || !item.answer || Boolean(todo?.pendingOf(item.id))"
    @pick="!guarding && !stale && item.answer && todo?.wake(item)"
  >
    <template #text>
      <span class="todo-from">
        <span v-if="band !== undefined" class="kit-dot" :class="`band-${band}`" />
        {{ laterSub(item) }}
      </span>
    </template>
  </kit-row>
  <div v-if="todo?.errorOf(item.id)" class="todo-fail mx-4 mb-3" role="alert">
    <p>{{ todo.errorOf(item.id)?.message }}</p>
    <button
      v-if="todo.errorOf(item.id)?.canRetry"
      :key="String(guarding)"
      type="button"
      class="todo-retry"
      :disabled="guarding || stale || Boolean(todo.pendingOf(item.id))"
      @click="!guarding && !stale && todo.retry(item)"
    >
      Try again
    </button>
  </div>
</template>
