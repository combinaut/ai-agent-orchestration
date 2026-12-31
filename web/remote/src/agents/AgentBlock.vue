<script setup lang="ts">
import AgentRowItem from "#app/agents/AgentRowItem.vue";
import { bandOf, isDone } from "#app/agents/words.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import { kList, kListItem } from "konsta/vue";
import { computed } from "vue";

/** One card of agents. Finished ones wait behind a row that opens. */
const { lead, rows, open } = defineProps<{
  lead?: AgentRow;
  rows: AgentRow[];
  open?: boolean;
  selected?: string;
  stale?: boolean;
}>();
const emit = defineEmits<{ pick: [id: string]; fold: [] }>();

const busy = computed(() => rows.filter((row) => !isDone(row)));
const done = computed(() => rows.filter(isDone));
const shown = computed(() => (open ? done.value : []));
</script>

<template>
  <k-list strong inset>
    <agent-row-item
      v-if="lead"
      :data-move="lead.id"
      :row="lead"
      :selected="lead.id === selected"
      :stale="stale"
      @pick="emit('pick', lead.id)"
    />
    <agent-row-item
      v-for="row in busy"
      :key="row.id"
      :data-move="row.id"
      :row="row"
      :sub="lead !== undefined"
      :selected="row.id === selected"
      :stale="stale"
      @pick="emit('pick', row.id)"
    />
    <k-list-item
      v-if="done[0]"
      :data-move="`fold:${done[0].id}`"
      link
      link-component="button"
      :link-props="{ type: 'button', 'aria-expanded': open ? 'true' : 'false' }"
      class="kit-row agent-fold"
      :class="{ 'kit-stale': stale, 'agent-fold-open': open }"
      @click="emit('fold')"
    >
      <template #content>
        <span class="agent-stripe" :class="`band-${bandOf(done[0])}`" aria-hidden="true" />
      </template>
      <template #title>
        <span class="agent-fold-text">{{ done.length }} finished</span>
      </template>
    </k-list-item>
    <agent-row-item
      v-for="row in shown"
      :key="row.id"
      :data-move="row.id"
      :row="row"
      :sub="lead !== undefined"
      :selected="row.id === selected"
      :stale="stale"
      @pick="emit('pick', row.id)"
    />
  </k-list>
</template>
