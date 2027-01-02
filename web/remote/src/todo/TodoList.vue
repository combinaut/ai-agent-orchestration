<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitIcon from "#app/kit/KitIcon.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitRow from "#app/kit/KitRow.vue";
import KitSource from "#app/kit/KitSource.vue";
import { useMoves } from "#app/kit/useMoves.ts";
import { bandFor } from "#app/todo/links.ts";
import type { Todo } from "#app/todo/Todo.ts";
import TodoCalm from "#app/todo/TodoCalm.vue";
import TodoCard from "#app/todo/TodoCard.vue";
import TodoFrom from "#app/todo/TodoFrom.vue";
import { useAnchor } from "#app/todo/useAnchor.ts";
import { emptyTitle, heroOf, isStale, laterOf, restOf } from "#app/todo/words.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { kList, kListItem } from "konsta/vue";
import { computed, ref } from "vue";

const { list, todo, paused } = defineProps<{
  list: TodoSnapshot;
  todo?: Todo;
  agents?: AgentsSnapshot;
  prs?: PrsSnapshot;
  selected?: string;
  paused: boolean;
}>();
const emit = defineEmits<{ pick: [id: string]; agent: [id: string] }>();

const localLater = ref(false);
const laterOpen = computed(() => todo?.laterOpen.value ?? localLater.value);
const toggleLater = () => (todo ? todo.toggleLater() : (localLater.value = !localLater.value));

const stale = computed(() => paused || isStale(list));
const empty = computed(() => emptyTitle(list, paused));
const next = computed(() => heroOf(list));
const rest = computed(() => restOf(list));
const later = computed(() => laterOf(list));
const offlineLine = computed(() => {
  if (!stale.value || (!next.value && !rest.value.length && !later.value.length)) {
    return "";
  }

  return paused
    ? "Offline — answers are off until your Mac reconnects."
    : "Answers are off while to-do data is out of date.";
});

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

useAnchor();
useMoves();
</script>

<template>
  <div
    @pointerdown="todo?.holdStart()"
    @pointerup="todo?.holdEnd()"
    @pointercancel="todo?.holdEnd()"
  >
    <kit-source name="To-do data" :status="list.status" :failures="list.failures" />
    <p v-if="offlineLine" class="kit-note" role="status">{{ offlineLine }}</p>
    <todo-card
      v-if="next"
      :key="next.id"
      :data-move="next.id"
      data-leaves
      :item="next"
      :todo="todo"
      :band="bandFor(next, agents)"
      :selected="next.id === selected"
      :stale="stale"
      @pick="emit('pick', next.id)"
    />
    <k-list v-if="rest.length" strong inset>
      <k-list-item
        v-for="item in rest"
        :key="item.id"
        :data-move="item.id"
        link
        link-component="button"
        :link-props="{ type: 'button', 'aria-current': item.id === selected ? 'true' : undefined }"
        class="kit-row todo-item"
        :class="{ 'kit-stale': stale }"
        @click="emit('pick', item.id)"
      >
        <template #inner>
          <span class="todo-row">
            <span class="todo-row-main">
              <span class="todo-row-title">{{ item.title }}</span>
              <todo-from :item="item" :band="bandFor(item, agents)" :stale="stale" in-row />
            </span>
            <span class="todo-row-end">
              <span v-if="item.age" class="todo-row-age">{{ item.age }}</span>
              <kit-icon name="go" class="todo-row-go" />
            </span>
          </span>
        </template>
      </k-list-item>
    </k-list>
    <todo-calm v-if="empty && !stale" :agents="agents" @agent="emit('agent', $event)" />
    <kit-empty
      v-else-if="empty"
      :title="empty"
      :text="isStale(list) ? 'Check your Mac or refresh in a moment.' : 'Offline view.'"
    />
    <k-list v-if="later.length" data-move="later" strong inset>
      <k-list-item
        link
        link-component="button"
        :link-props="{ type: 'button', 'aria-expanded': laterOpen ? 'true' : 'false' }"
        class="kit-row todo-later-fold"
        :class="{ 'kit-stale': stale, 'todo-later-open': laterOpen }"
        @click="toggleLater"
      >
        <template #title>
          <span class="todo-later-label">{{ later.length }} for later</span>
        </template>
      </k-list-item>
      <template v-if="laterOpen">
        <template v-for="item in later" :key="item.id">
          <kit-row
            :title="item.title"
            :stale="stale"
            :disabled="stale || !item.answer || Boolean(todo?.pendingOf(item.id))"
            @pick="item.answer && todo?.wake(item)"
          >
            <template #text>
              <span class="todo-from">
                <span
                  v-if="bandFor(item, agents) !== undefined"
                  class="kit-dot"
                  :class="`band-${bandFor(item, agents)}`"
                />
                {{ laterSub(item) }}
              </span>
            </template>
          </kit-row>
          <div v-if="todo?.errorOf(item.id)" class="todo-fail mx-4 mb-3" role="alert">
            <p>{{ todo.errorOf(item.id)?.message }}</p>
            <button
              v-if="todo.errorOf(item.id)?.canRetry"
              type="button"
              class="todo-retry"
              :disabled="stale || Boolean(todo.pendingOf(item.id))"
              @click="todo.retry(item)"
            >
              Try again
            </button>
          </div>
        </template>
      </template>
    </k-list>
    <p v-if="list.omitted > 0" class="kit-footnote">+{{ list.omitted }} more items not shown</p>
    <div v-if="todo?.notice.value" class="todo-toast" role="status">
      <kit-mark sign="okay" />
      {{ todo.notice.value }}
    </div>
  </div>
</template>
