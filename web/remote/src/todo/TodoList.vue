<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitList from "#app/kit/KitList.vue";
import KitRow from "#app/kit/KitRow.vue";
import KitSource from "#app/kit/KitSource.vue";
import KitTime from "#app/kit/KitTime.vue";
import { bandOf, emptyTitle, hintsOf, isStale, openCount, sectionsOf } from "#app/todo/words.ts";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { computed } from "vue";

const { list, paused } = defineProps<{ list: TodoSnapshot; selected?: string; paused: boolean }>();
const emit = defineEmits<{ pick: [id: string] }>();

const stale = computed(() => paused || isStale(list));
const empty = computed(() => emptyTitle(list, paused));
const emptyText = computed(() => {
  if (isStale(list)) {
    return "Check the Mac or refresh in a moment.";
  }

  return paused ? "Read-only view." : "Your agents keep working. Read-only view.";
});
const summary = computed(() => {
  if (list.failures.length > 0) {
    return "Partial data · ";
  }

  const count = openCount(list);

  if (count === 0) {
    return "";
  }

  return count === 1 ? "1 item needs you · " : `${count} items need you · `;
});
</script>

<template>
  <p v-if="list.status.kind === 'Live'" class="kit-soft pt-2 px-safe-4 text-sm" aria-live="polite">
    {{ summary }}Updated
    <kit-time :utc="list.captured_utc" />
  </p>
  <kit-source name="To-do data" :status="list.status" :failures="list.failures" />
  <kit-list v-for="section in sectionsOf(list)" :key="section.title" :title="section.title">
    <kit-row
      v-for="item in section.items"
      :key="item.id"
      :title="item.title"
      :text="item.owner"
      :after="item.age ?? undefined"
      :band="bandOf(item)"
      :selected="item.id === selected"
      :stale="stale"
      @pick="emit('pick', item.id)"
    >
      <span :class="{ 'text-sm': item.kind.kind === 'Stuck' }">
        {{ hintsOf(item).join(" · ") }}
      </span>
    </kit-row>
  </kit-list>
  <kit-empty v-if="empty" :title="empty" :text="emptyText" />
  <p v-if="list.omitted > 0" class="kit-soft px-safe-4 pb-2">
    +{{ list.omitted }} more items not shown
  </p>
  <p v-if="list.snoozed > 0" class="kit-soft px-safe-4 pb-4">{{ list.snoozed }} snoozed on Mac</p>
</template>
