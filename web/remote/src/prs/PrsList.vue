<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitList from "#app/kit/KitList.vue";
import KitSource from "#app/kit/KitSource.vue";
import { useMoves } from "#app/kit/useMoves.ts";
import PrsRow from "#app/prs/PrsRow.vue";
import { emptyText, emptyTitle, hasManyRepos, isFresh, isReady } from "#app/prs/words.ts";
import { bandFor } from "#app/todo/links.ts";
import type { AgentsSnapshot } from "#app/types/AgentsSnapshot.ts";
import type { PrsSnapshot } from "#app/types/PrsSnapshot.ts";
import { computed } from "vue";

const { list, paused } = defineProps<{
  list: PrsSnapshot;
  agents?: AgentsSnapshot;
  selected?: string;
  paused: boolean;
}>();
const emit = defineEmits<{ pick: [id: string] }>();

const fresh = computed(() => isFresh(list, paused));
const sections = computed(() =>
  [
    { title: "Ready for you", items: list.items.filter(isReady) },
    { title: "In work", items: list.items.filter((item) => !isReady(item)) },
  ].filter(({ items }) => items.length > 0),
);
const empty = computed(() => emptyTitle(list, paused));
const showNote = computed(() => list.status.kind === "Live" || list.status.kind === "Stale");
useMoves();
</script>

<template>
  <kit-source name="PR data" :status="list.status" :failures="list.failures" />
  <p v-if="list.unreadable > 0" class="kit-banner" role="alert">
    {{ list.unreadable }} unreadable · excluded from the list
  </p>
  <kit-list v-for="section in sections" :key="section.title" :title="section.title">
    <prs-row
      v-for="item in section.items"
      :key="item.id"
      :data-move="item.id"
      :item="item"
      :band="bandFor(item, agents)"
      :fresh="fresh"
      :with-repo="hasManyRepos(list)"
      :selected="item.id === selected"
      @pick="emit('pick', item.id)"
    />
  </kit-list>
  <kit-empty v-if="empty" :title="empty" :text="emptyText(list)" />
  <p v-if="list.omitted > 0" class="kit-footnote">+{{ list.omitted }} more PRs not shown</p>
  <p v-if="showNote" class="kit-footnote">CI and the sweep are checked again at the merge.</p>
</template>
