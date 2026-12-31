<script setup lang="ts">
import AgentRowItem from "#app/agents/AgentRowItem.vue";
import KitFact from "#app/kit/KitFact.vue";
import KitMark from "#app/kit/KitMark.vue";
import KitSource from "#app/kit/KitSource.vue";
import { updatedOf } from "#app/kit/source.ts";
import KitTime from "#app/kit/KitTime.vue";
import PrsLink from "#app/prs/PrsLink.vue";
import { isFresh, refOf, signFor, statusOf, stepsOf } from "#app/prs/words.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import type { PrItem } from "#app/types/PrItem.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import { kList } from "konsta/vue";
import { computed } from "vue";

const { list, item, paused, inPush } = defineProps<{
  list: PrsSnapshot;
  item?: PrItem;
  agent?: AgentRow;
  agentStale?: boolean;
  paused?: boolean;
  inPush?: boolean;
}>();
const emit = defineEmits<{ agent: [id: string] }>();

const fresh = computed(() => isFresh(list, paused));
const updated = computed(() => updatedOf(list));
</script>

<template>
  <kit-source name="PR data" :status="list.status" :failures="list.failures" />
  <p v-if="list.unreadable > 0" class="kit-banner" role="alert">
    {{ list.unreadable }} unreadable · excluded from the list
  </p>
  <div class="px-safe-4 pb-4">
    <template v-if="item">
      <h3
        v-if="inPush"
        class="text-start text-[1.5rem] leading-tight font-bold tracking-tight wrap-anywhere"
      >
        {{ item.title }}
      </h3>
      <p class="prs-status" :class="[`prs-${signFor(item, fresh)}`, { 'kit-stale': !fresh }]">
        <kit-mark :sign="signFor(item, fresh)" />
        {{ statusOf(item) }}
      </p>
      <ul class="prs-steps" :class="{ 'kit-stale': !fresh }">
        <li v-for="step in stepsOf(item)" :key="step.text">
          <kit-mark :sign="fresh ? step.sign : 'calm'" />
          <span class="min-w-0">{{ step.text }}</span>
        </li>
      </ul>
      <k-list v-if="agent" strong inset class="prs-agent">
        <agent-row-item :row="agent" :stale="agentStale" @pick="emit('agent', agent.id)" />
      </k-list>
      <dl class="kit-facts @container" :class="{ 'kit-stale': !fresh }">
        <kit-fact label="Pull request">{{ refOf(item) }}</kit-fact>
        <kit-fact v-if="item.owner && !agent" label="Agent">{{ item.owner }}</kit-fact>
        <kit-fact v-if="item.base" label="Into">{{ item.base }}</kit-fact>
        <kit-fact v-if="item.head_short" label="Commit">{{ item.head_short }}</kit-fact>
        <kit-fact v-if="updated !== undefined" label="Updated">
          <kit-time :utc="updated" />
        </kit-fact>
      </dl>
      <prs-link v-if="!inPush" :url="item.url" class="mt-3" />
    </template>
    <p class="kit-soft mt-3 px-2 text-sm">CI and the sweep are checked again at the merge.</p>
  </div>
</template>
