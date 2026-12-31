<script setup lang="ts">
import AiIcon from "#app/agents/AiIcon.vue";
import { aiText, bandOf, roleText, stateOf } from "#app/agents/words.ts";
import KitFact from "#app/kit/KitFact.vue";
import KitSource from "#app/kit/KitSource.vue";
import { isStale, updatedOf } from "#app/kit/source.ts";
import KitTime from "#app/kit/KitTime.vue";
import type { AgentRow } from "#app/types/AgentRow.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import { computed } from "vue";

const { list, item, paused } = defineProps<{
  list: AgentsSnapshot;
  item?: AgentRow;
  paused?: boolean;
}>();

const stale = computed(() => paused || isStale(list));
const updated = computed(() => updatedOf(list));
const state = computed(() => (item ? stateOf(item.state) : undefined));
</script>

<template>
  <kit-source name="Herdr" :status="list.status" />
  <p v-if="list.order_degraded" class="kit-banner" role="status">
    Sidebar order unavailable; showing default colours.
  </p>
  <div class="px-safe-4 pb-4">
    <p v-if="item" class="mt-1 flex items-center gap-2 wrap-anywhere">
      <span class="kit-dot" :class="`band-${bandOf(item)}`" aria-hidden="true" />
      {{ roleText(item) }}
    </p>
    <dl
      v-if="item && state"
      class="@container mt-3"
      :class="{ 'kit-stale rounded-xl px-3': stale }"
    >
      <kit-fact label="State">
        <span class="inline-flex items-center gap-2">
          <span class="agent-state-dot" :class="`state-${state.dot}`" aria-hidden="true" />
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
    <p class="kit-soft mt-3 text-sm">
      Read-only view. Live updates pause when you lock or leave this screen.
    </p>
  </div>
</template>
