<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitList from "#app/kit/KitList.vue";
import KitRow from "#app/kit/KitRow.vue";
import KitSource from "#app/kit/KitSource.vue";
import KitTime from "#app/kit/KitTime.vue";
import {
  PR_SETUP,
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
const count = computed(() => totalCount(list));
const showNote = computed(() => list.status.kind === "Live" || list.status.kind === "Stale");
const livePrefix = computed(() => {
  if (list.unreadable > 0) {
    return `${count.value} readable · Partial data · `;
  }

  return list.failures.length > 0
    ? `${count.value} open · Partial data · `
    : `${count.value} open · Updated `;
});
</script>

<template>
  <p v-if="list.status.kind === 'Live'" class="kit-soft px-4 pt-2 text-sm" aria-live="polite">
    {{ livePrefix }}
    <kit-time :utc="list.captured_utc" />
  </p>
  <p v-else-if="list.status.kind === 'Stale'" class="kit-soft px-4 pt-2 text-sm" aria-live="polite">
    {{ count }} open · PR data from
    <kit-time :utc="list.status.data.last_ok_utc" />
  </p>
  <kit-source name="PR data" :status="list.status" :setup="PR_SETUP" :failures="list.failures" />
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
  <p v-if="list.omitted > 0" class="kit-soft px-4 pb-2">+{{ list.omitted }} more PRs not shown</p>
  <p v-if="showNote" class="kit-soft px-4 pb-4 text-sm">
    CI and the sweep are checked again at the merge.
  </p>
</template>
