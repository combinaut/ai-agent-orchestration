<script setup lang="ts">
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitScreen from "#app/kit/KitScreen.vue";
import KitSplit from "#app/kit/KitSplit.vue";
import KitTabs from "#app/kit/KitTabs.vue";
import type { Live } from "#app/live/Live.ts";
import LivePause from "#app/live/LivePause.vue";
import type { Session } from "#app/session/Session.ts";
import SignOut from "#app/session/SignOut.vue";
import type { TodoSnapshot } from "#app/types/TodoSnapshot.ts";
import { computed, ref } from "vue";

const { session, live } = defineProps<{ session: Session; live: Live }>();
const { pause } = live;
const { todo } = live.data;

const TABS = [
  { name: "todo", label: "To do", icon: "todo" },
  { name: "agents", label: "Agents", icon: "agents" },
  { name: "prs", label: "PRs", icon: "prs" },
  { name: "machine", label: "Machine", icon: "machine" },
  { name: "safety", label: "Safety", icon: "safety" },
] as const;

/** Snoozed items are not counted. */
const openCount = (list?: TodoSnapshot) =>
  list ? list.merges.length + list.questions.length + list.stuck.length + list.omitted : 0;

const active = ref<(typeof TABS)[number]["name"]>("todo");
const tabs = computed(() =>
  TABS.map((tab) => ({ ...tab, count: tab.name === "todo" ? openCount(todo.value) : 0 })),
);
const dataFrom = computed(() =>
  active.value === "safety" ? undefined : live.data[active.value].value?.captured_utc,
);
const label = computed(() => TABS.find((tab) => tab.name === active.value)?.label ?? "");
</script>

<template>
  <div class="h-full" @click="session.tapped($event)">
    <kit-split :label="label" detail-label="Selected item">
      <template #list>
        <kit-screen :title="label">
          <live-pause v-if="pause" :pause="pause" :data-from="dataFrom" />
          <sign-out v-if="active === 'safety'" :session="session" />
          <kit-empty v-else title="This screen is not here yet" />
        </kit-screen>
      </template>
      <template #tabs>
        <kit-tabs :tabs="tabs" :active="active" @pick="active = $event" />
      </template>
    </kit-split>
  </div>
</template>
