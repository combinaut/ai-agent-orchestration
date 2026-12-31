<script setup lang="ts">
import AgentRowItem from "#app/agents/AgentRowItem.vue";
import { emptyTitle, groupRows, isFilled, workingCount } from "#app/agents/words.ts";
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitSource from "#app/kit/KitSource.vue";
import { isStale } from "#app/kit/source.ts";
import KitTime from "#app/kit/KitTime.vue";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import { kBlockTitle, kList } from "konsta/vue";
import { computed } from "vue";

const { list, paused } = defineProps<{
  list: AgentsSnapshot;
  selected?: string;
  paused: boolean;
}>();
const emit = defineEmits<{ pick: [id: string] }>();

const stale = computed(() => paused || isStale(list));
const empty = computed(() => emptyTitle(list, paused));
const groups = computed(() => list.groups.map(groupRows).filter(isFilled));
</script>

<template>
  <p v-if="list.status.kind === 'Live'" class="kit-soft pt-2 px-safe-4 text-sm" aria-live="polite">
    {{ workingCount(list) }} working · Updated
    <kit-time :utc="list.captured_utc" />
  </p>
  <kit-source name="Herdr" :status="list.status" />
  <p v-if="list.order_degraded" class="kit-banner" role="status">
    Sidebar order unavailable; showing default colours.
  </p>
  <k-list v-if="list.coordinator" strong inset>
    <agent-row-item
      :row="list.coordinator"
      :selected="list.coordinator.id === selected"
      :stale="stale"
      @pick="emit('pick', list.coordinator.id)"
    />
  </k-list>
  <template v-if="groups.length > 0">
    <k-block-title component="h2">Architects and their workers</k-block-title>
    <k-list v-for="rows in groups" :key="rows[0].id" strong inset>
      <agent-row-item
        v-for="row in rows"
        :key="row.id"
        :row="row"
        :selected="row.id === selected"
        :stale="stale"
        @pick="emit('pick', row.id)"
      />
    </k-list>
  </template>
  <template v-if="list.others.length > 0">
    <k-block-title component="h2">Other agents</k-block-title>
    <k-list strong inset>
      <agent-row-item
        v-for="row in list.others"
        :key="row.id"
        :row="row"
        :selected="row.id === selected"
        :stale="stale"
        @pick="emit('pick', row.id)"
      />
    </k-list>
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
  <p v-if="list.omitted > 0" class="kit-soft px-safe-4 pb-4">
    +{{ list.omitted }} more agents not shown
  </p>
</template>
