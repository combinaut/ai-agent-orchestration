<script setup lang="ts">
import AgentBlock from "#app/agents/AgentBlock.vue";
import { emptyTitle, groupRows, isFilled } from "#app/agents/words.ts";
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitSource from "#app/kit/KitSource.vue";
import { useMoves } from "#app/kit/useMoves.ts";
import { isStale } from "#app/kit/source.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import { kBlockTitle } from "konsta/vue";
import { computed } from "vue";

const { list, paused } = defineProps<{
  list: AgentsSnapshot;
  selected?: string;
  /** The cards whose finished agents are shown. */
  open?: ReadonlySet<string>;
  paused: boolean;
}>();
const emit = defineEmits<{ pick: [id: string]; fold: [card: string] }>();

const stale = computed(() => paused || isStale(list));
const empty = computed(() => emptyTitle(list, paused));
const cards = computed(() =>
  list.groups
    .filter((group) => isFilled(groupRows(group)))
    .map(({ architect, band, workers }) => ({
      name: architect?.id ?? `band ${band}`,
      lead: architect ?? undefined,
      rows: workers,
    })),
);
useMoves();
</script>

<template>
  <kit-source name="Herdr" :status="list.status" />
  <p v-if="list.order_degraded" class="kit-banner" role="status">
    Sidebar order unavailable; showing default colours.
  </p>
  <agent-block
    v-if="list.coordinator"
    data-move="coordinator"
    data-leaves
    :lead="list.coordinator"
    :rows="[]"
    :selected="selected"
    :stale="stale"
    @pick="emit('pick', $event)"
  />
  <agent-block
    v-for="{ name, lead, rows } in cards"
    :key="name"
    :data-move="`card:${name}`"
    data-leaves
    :lead="lead"
    :rows="rows"
    :open="open?.has(name)"
    :selected="selected"
    :stale="stale"
    @pick="emit('pick', $event)"
    @fold="emit('fold', name)"
  />
  <template v-if="list.others.length > 0">
    <k-block-title component="h2">Other agents</k-block-title>
    <agent-block
      data-move="others"
      data-leaves
      :rows="list.others"
      :open="open?.has('others')"
      :selected="selected"
      :stale="stale"
      @pick="emit('pick', $event)"
      @fold="emit('fold', 'others')"
    />
  </template>
  <kit-empty
    v-if="empty"
    :title="empty"
    :text="
      isStale(list)
        ? 'Check the Mac or refresh in a moment.'
        : 'Running agents appear here automatically.'
    "
  />
  <p v-if="list.omitted > 0" class="kit-footnote">+{{ list.omitted }} more agents not shown</p>
</template>
