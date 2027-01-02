<script setup lang="ts">
import KitFact from "#app/kit/KitFact.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitSource from "#app/kit/KitSource.vue";
import { updatedOf } from "#app/kit/source.ts";
import KitTime from "#app/kit/KitTime.vue";
import { gatesOf } from "#app/prs/words.ts";
import { agentIdFor, safeHttpsUrl } from "#app/todo/links.ts";
import type { Todo } from "#app/todo/Todo.ts";
import TodoActions from "#app/todo/TodoActions.vue";
import { isStale, stuckSign, stuckText } from "#app/todo/words.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { computed } from "vue";

const { list, item, agents, paused } = defineProps<{
  list: TodoSnapshot;
  item?: TodoItem;
  todo?: Todo;
  agents?: AgentsSnapshot;
  pr?: PrItem;
  paused?: boolean;
}>();
const emit = defineEmits<{ agent: [id: string] }>();

const stale = computed(() => paused || isStale(list));
const updated = computed(() => updatedOf(list));
const agentId = computed(() => (item ? agentIdFor(item, agents) : undefined));
const safeLink = computed(
  () =>
    item &&
    (safeHttpsUrl(item.answer?.link) ??
      safeHttpsUrl(item.kind.kind === "Merge" ? item.kind.data.pr_url : undefined)),
);
</script>

<template>
  <kit-source name="To-do data" :status="list.status" :failures="list.failures" />
  <div v-if="item" class="px-safe-4 pb-2" :class="{ 'kit-stale': stale }">
    <p v-if="paused && item.answer" class="kit-note mt-0 mb-2 px-0!" role="status">
      Offline — answers are off until your Mac reconnects.
    </p>
    <p v-if="todo?.draftCleared.value" class="kit-note" role="status">
      {{ todo.notice.value }}
    </p>
    <p v-if="item.answer?.why" class="todo-why">{{ item.answer.why }}</p>
    <p v-if="item.text_on_mac" class="todo-mac">The rest of this text is on your Mac.</p>
    <ul v-if="pr && gatesOf(pr).length" class="todo-gates">
      <li v-for="gate in gatesOf(pr)" :key="gate">
        <kit-mark sign="okay" />
        {{ gate }}
      </li>
    </ul>
    <button
      v-if="item.kind.kind === 'Stuck' && !item.answer && agentId"
      type="button"
      class="todo-btn todo-btn-pick mt-4"
      @click="emit('agent', agentId)"
    >
      Open {{ item.owner }}
    </button>
    <todo-actions
      :key="JSON.stringify([item.id, item.answer?.version])"
      v-else
      :item="item"
      :todo="todo"
      :stale="stale"
      in-sheet
    />
    <dl class="kit-facts @container">
      <kit-fact v-if="safeLink" :label="item.kind.kind === 'Merge' ? 'GitHub' : 'Link'">
        <a
          class="kit-link -my-2 inline-flex min-h-11 items-center"
          :href="safeLink"
          target="_blank"
          rel="noopener noreferrer"
        >
          {{ item.kind.kind === "Merge" ? `Open ${item.kind.data.pr_label}` : "Open link" }}
        </a>
      </kit-fact>
      <kit-fact v-if="pr" label="Commit">{{ pr.head_short }}</kit-fact>
      <kit-fact v-if="item.kind.kind === 'Stuck'" label="State">
        <span class="inline-flex items-center gap-2">
          <kit-mark :sign="stale ? 'calm' : stuckSign(item.kind.data.reason)" />
          {{ stuckText(item.kind.data.reason, item.kind.data.minutes) }}
        </span>
      </kit-fact>
      <kit-fact v-if="updated !== undefined" label="Updated"><kit-time :utc="updated" /></kit-fact>
    </dl>
  </div>
</template>
