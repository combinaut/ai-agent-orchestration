<script setup lang="ts">
import KitFact from "#app/kit/KitFact.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitSource from "#app/kit/KitSource.vue";
import { updatedOf } from "#app/kit/source.ts";
import KitTime from "#app/kit/KitTime.vue";
import TodoBody from "#app/todo/TodoBody.vue";
import { isStale, stuckSign, stuckText } from "#app/todo/words.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { TodoItem } from "#app/types/TodoItem.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { computed } from "vue";

const { list, paused } = defineProps<{
  list: TodoSnapshot;
  item?: TodoItem;
  pr?: PrItem;
  paused?: boolean;
}>();

const stale = computed(() => paused || isStale(list));
const updated = computed(() => updatedOf(list));
</script>

<template>
  <kit-source name="To-do data" :status="list.status" :failures="list.failures" />
  <div v-if="item" class="px-safe-4 pb-2" :class="{ 'kit-stale': stale }">
    <p v-if="item.text_on_mac" class="todo-mac">The rest of this text is on your Mac.</p>
    <todo-body :item="item" :pr="pr" />
    <dl class="kit-facts @container">
      <kit-fact v-if="item.kind.kind === 'Merge'" label="GitHub">
        <a
          class="kit-link -my-2 inline-flex min-h-11 items-center"
          :href="item.kind.data.pr_url"
          target="_blank"
          rel="noopener noreferrer"
        >
          Open {{ item.kind.data.pr_label }}
        </a>
      </kit-fact>
      <kit-fact v-if="pr" label="Commit">{{ pr.head_short }}</kit-fact>
      <kit-fact v-if="item.kind.kind === 'Stuck'" label="State">
        <span class="inline-flex items-center gap-2">
          <kit-mark :sign="stale ? 'calm' : stuckSign(item.kind.data.reason)" />
          <span>{{ stuckText(item.kind.data.reason, item.kind.data.minutes) }}</span>
        </span>
      </kit-fact>
      <kit-fact v-if="updated !== undefined" label="Updated">
        <kit-time :utc="updated" />
      </kit-fact>
    </dl>
  </div>
</template>
