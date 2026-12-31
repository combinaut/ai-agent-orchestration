<script setup lang="ts">
import AiIcon from "#app/agents/AiIcon.vue";
import { aiText, bandOf, SIGNS, stateOf, taskOf } from "#app/agents/words.ts";
import KitMark from "#app/kit/KitMark.vue";
import type { AgentRow } from "#app/types/AgentRow.ts";
import { kListItem } from "konsta/vue";
import { computed } from "vue";

const { row } = defineProps<{ row: AgentRow; selected?: boolean; stale?: boolean }>();
const emit = defineEmits<{ pick: [] }>();

const state = computed(() => stateOf(row.state));
const task = computed(() => taskOf(row));
</script>

<template>
  <k-list-item
    link
    link-component="button"
    :link-props="{ type: 'button', 'aria-current': selected ? 'true' : undefined }"
    class="kit-row agent-row"
    :class="{ 'kit-stale': stale }"
    :title="row.name"
    title-wrap-class="items-start!"
    title-font-size-ios="text-[1.0625rem]"
    title-font-size-material="text-base"
    @click="emit('pick')"
  >
    <template #content>
      <span
        class="agent-stripe"
        :class="[`band-${bandOf(row)}`, { 'agent-sub': row.role.kind === 'Worker' }]"
        aria-hidden="true"
      />
    </template>
    <template #text>
      <span v-if="task" class="agent-task">{{ task }}</span>
      <span class="flex items-center gap-1.5" :class="{ 'mt-0.5': task }">
        <ai-icon :family="row.family" />
        <span class="min-w-0 truncate">{{ aiText(row) }}</span>
      </span>
    </template>
    <template #footer>
      <span class="mt-0.5 inline-flex items-center gap-1.5 text-sm">
        <kit-mark :sign="SIGNS[state.dot]" />
        <span>{{ state.label }}</span>
      </span>
    </template>
  </k-list-item>
</template>
