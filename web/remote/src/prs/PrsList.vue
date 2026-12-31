<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitList from "#app/kit/KitList.vue";
import KitRow from "#app/kit/KitRow.vue";
import KitSource from "#app/kit/KitSource.vue";
import KitTime from "#app/kit/KitTime.vue";
import {
  bandFor,
  emptyText,
  emptyTitle,
  gateText,
  isFresh,
  stateOf,
  subtitleOf,
  totalCount,
} from "#app/prs/words.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import { computed } from "vue";

const { list, paused } = defineProps<{ list: PrsSnapshot; selected?: string; paused: boolean }>();
const emit = defineEmits<{ pick: [id: string] }>();

const fresh = computed(() => isFresh(list, paused));
const stale = computed(() => !fresh.value);
const empty = computed(() => emptyTitle(list, paused));
const count = computed(() => `${totalCount(list)} ${list.unreadable > 0 ? "readable" : "open"}`);
const showNote = computed(() => list.status.kind === "Live" || list.status.kind === "Stale");
const partial = computed(() => list.unreadable > 0 || list.failures.length > 0);
</script>

<template>
  <p v-if="list.status.kind === 'Live'" class="kit-soft pt-2 px-safe-4 text-sm" aria-live="polite">
    {{ count }} · {{ partial ? "Partial data ·" : "Updated" }}
    <kit-time :utc="list.captured_utc" />
  </p>
  <p
    v-else-if="list.status.kind === 'Stale'"
    class="kit-soft pt-2 px-safe-4 text-sm"
    aria-live="polite"
  >
    {{ count }} · PR data from
    <kit-time :utc="list.status.data.last_ok_utc" />
  </p>
  <p v-else-if="list.status.kind === 'Unconfigured'" class="kit-soft pt-2 px-safe-4 text-sm">
    Setup ·
    <kit-time :utc="list.captured_utc" />
  </p>
  <kit-source name="PR data" :status="list.status" :failures="list.failures" />
  <p v-if="list.unreadable > 0" class="kit-banner" role="alert">
    {{ list.unreadable }} unreadable · excluded from the list
  </p>
  <kit-list v-if="list.items.length > 0" title="Open pull requests">
    <kit-row
      v-for="item in list.items"
      :key="item.id"
      :title="item.title"
      :text="subtitleOf(item)"
      :band="bandFor(item, fresh)"
      :selected="item.id === selected"
      :stale="stale"
      @pick="emit('pick', item.id)"
    >
      {{ stateOf(item.state).label }} · Gate: {{ gateText(item.gate, fresh) }}
    </kit-row>
  </kit-list>
  <kit-empty v-if="empty" :title="empty" :text="emptyText(list)" />
  <p v-if="list.omitted > 0" class="kit-soft px-safe-4 pb-2">
    +{{ list.omitted }} more PRs not shown
  </p>
  <p v-if="showNote" class="kit-soft px-safe-4 pb-4 text-sm">
    CI and the sweep are checked again at the merge.
  </p>
</template>
