<script setup lang="ts">
import AiIcon from "#app/agents/AiIcon.vue";
import { aiText, bandOf, roleText, SIGNS, stateOf, taskOf } from "#app/agents/words.ts";
import KitFact from "#app/kit/KitFact.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitSource from "#app/kit/KitSource.vue";
import { isStale, updatedOf } from "#app/kit/source.ts";
import KitTime from "#app/kit/KitTime.vue";
import type { AgentRow } from "#app/types/AgentRow.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import { computed } from "vue";

const { list, item, paused, inPush } = defineProps<{
  list: AgentsSnapshot;
  item?: AgentRow;
  paused?: boolean;
  inPush?: boolean;
}>();

const stale = computed(() => paused || isStale(list));
const updated = computed(() => updatedOf(list));
const state = computed(() => (item ? stateOf(item.state) : undefined));
const task = computed(() => (item ? taskOf(item) : undefined));
</script>

<template>
  <kit-source name="Herdr" :status="list.status" />
  <p v-if="list.order_degraded" class="kit-banner" role="status">
    Sidebar order unavailable; showing default colours.
  </p>
  <div class="px-safe-4 pb-4">
    <p v-if="item && !inPush" class="mt-1 flex items-center gap-2 wrap-anywhere">
      <span class="kit-dot" :class="`band-${bandOf(item)}`" aria-hidden="true" />
      {{ roleText(item) }}
    </p>
    <p v-if="task" class="agent-task-card" :class="{ 'kit-stale': stale }">
      {{ task }}
    </p>
    <dl v-if="item && state" class="kit-facts @container" :class="{ 'kit-stale': stale }">
      <kit-fact label="State">
        <span class="inline-flex items-center gap-2">
          <kit-mark :sign="SIGNS[state.dot]" />
          <span>{{ state.label }}</span>
        </span>
      </kit-fact>
      <kit-fact label="AI">
        <span class="inline-flex items-center gap-1.5">
          <ai-icon :family="item.family" />
          <span>{{ aiText(item) }}</span>
        </span>
      </kit-fact>
      <kit-fact v-if="updated !== undefined" label="Updated">
        <kit-time :utc="updated" />
      </kit-fact>
    </dl>
    <p class="kit-soft mt-3 px-2 text-sm">
      Read-only view. Live updates pause when you lock or leave this screen.
    </p>
  </div>
</template>
