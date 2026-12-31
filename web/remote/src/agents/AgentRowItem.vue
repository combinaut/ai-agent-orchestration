<script setup lang="ts">
import AiIcon from "#app/agents/AiIcon.vue";
import { bandOf, familyOf, isWorking, rowWord, SIGNS, stateOf, taskOf } from "#app/agents/words.ts";
import KitMark from "#app/kit/KitMark.vue";
import KitWork from "#app/kit/KitWork.vue";
import type { AgentRow } from "#app/types/AgentRow.ts";
import { kListItem } from "konsta/vue";
import { computed } from "vue";

const { row } = defineProps<{
  row: AgentRow;
  sub?: boolean;
  selected?: boolean;
  stale?: boolean;
}>();
const emit = defineEmits<{ pick: [] }>();

const dot = computed(() => stateOf(row.state).dot);
const task = computed(() => taskOf(row));
</script>

<template>
  <k-list-item
    link
    link-component="button"
    :link-props="{ type: 'button', 'aria-current': selected ? 'true' : undefined }"
    class="kit-row agent-row"
    :class="{ 'kit-stale': stale, 'agent-sub': sub }"
    @click="emit('pick')"
  >
    <template #content>
      <span class="agent-stripe" :class="`band-${bandOf(row)}`" aria-hidden="true" />
    </template>
    <template #media>
      <ai-icon :family="row.family" />
      <span class="sr-only">{{ familyOf(row.family).label }}</span>
    </template>
    <template #inner>
      <span class="agent-line">
        <span class="min-w-0 flex-1">
          <span class="agent-name">{{ row.name }}</span>
          <span v-if="task" class="agent-task">{{ task }}</span>
        </span>
        <span class="agent-state" :class="`agent-state-${dot}`">
          <template v-if="isWorking(row)">
            <kit-work :band="bandOf(row)" />
            <span class="sr-only">Working</span>
          </template>
          <template v-else>
            {{ rowWord(row) }}
            <kit-mark v-if="dot !== 'idle'" :sign="SIGNS[dot]" />
          </template>
        </span>
      </span>
    </template>
  </k-list-item>
</template>
