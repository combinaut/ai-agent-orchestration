<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitRow from "#app/kit/KitRow.vue";
import KitSource from "#app/kit/KitSource.vue";
import { useMoves } from "#app/kit/useMoves.ts";
import { bandFor, prFor } from "#app/todo/links.ts";
import TodoCalm from "#app/todo/TodoCalm.vue";
import TodoCard from "#app/todo/TodoCard.vue";
import TodoFrom from "#app/todo/TodoFrom.vue";
import { emptyTitle, isStale, orderedOf } from "#app/todo/words.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { kList } from "konsta/vue";
import { computed } from "vue";

const { list, paused } = defineProps<{
  list: TodoSnapshot;
  agents?: AgentsSnapshot;
  prs?: PrsSnapshot;
  selected?: string;
  paused: boolean;
}>();
const emit = defineEmits<{ pick: [id: string]; agent: [id: string] }>();

const stale = computed(() => paused || isStale(list));
const empty = computed(() => emptyTitle(list, paused));
const next = computed(() => orderedOf(list)[0]);
const rest = computed(() => orderedOf(list).slice(1));
useMoves();
</script>

<template>
  <kit-source name="To-do data" :status="list.status" :failures="list.failures" />
  <todo-card
    v-if="next"
    :key="next.id"
    :data-move="next.id"
    data-leaves
    :item="next"
    :band="bandFor(next, agents)"
    :pr="prFor(next, prs, paused)"
    :selected="next.id === selected"
    :stale="stale"
    @pick="emit('pick', next.id)"
  />
  <k-list v-if="rest.length > 0" strong inset>
    <kit-row
      v-for="item in rest"
      :key="item.id"
      :data-move="item.id"
      :title="item.title"
      :after="item.age ?? undefined"
      :selected="item.id === selected"
      :stale="stale"
      @pick="emit('pick', item.id)"
    >
      <template #text>
        <todo-from :item="item" :band="bandFor(item, agents)" :stale="stale" in-row />
      </template>
    </kit-row>
  </k-list>
  <todo-calm v-if="empty && !stale" :agents="agents" @agent="emit('agent', $event)" />
  <kit-empty
    v-else-if="empty"
    :title="empty"
    :text="isStale(list) ? 'Check the Mac or refresh in a moment.' : 'Read-only view.'"
  />
  <p v-if="list.omitted > 0" class="kit-footnote">+{{ list.omitted }} more items not shown</p>
  <p v-if="list.snoozed > 0" class="kit-footnote">{{ list.snoozed }} snoozed on Mac</p>
</template>
