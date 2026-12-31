<script setup lang="ts">
import KitDetail from "#app/kit/KitDetail.vue";
import KitEmpty from "#app/kit/KitEmpty.vue";
import KitScreen from "#app/kit/KitScreen.vue";
import KitSheet from "#app/kit/KitSheet.vue";
import KitSplit from "#app/kit/KitSplit.vue";
import KitTabs from "#app/kit/KitTabs.vue";
import { useSelection } from "#app/kit/useSelection.ts";
import { useWide } from "#app/kit/useWide.ts";
import type { Live } from "#app/live/Live.ts";
import LivePause from "#app/live/LivePause.vue";
import type { Session } from "#app/session/Session.ts";
import SignOut from "#app/session/SignOut.vue";
import TodoDetail from "#app/todo/TodoDetail.vue";
import TodoList from "#app/todo/TodoList.vue";
import { emptyTitle, itemsOf, openCount } from "#app/todo/words.ts";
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

const active = ref<(typeof TABS)[number]["name"]>("todo");
const tabs = computed(() =>
  TABS.map((tab) => ({
    ...tab,
    count: tab.name === "todo" && todo.value ? openCount(todo.value) : 0,
  })),
);
const dataFrom = computed(() =>
  active.value === "safety" ? undefined : live.data[active.value].value?.captured_utc,
);
const label = computed(() => TABS.find((tab) => tab.name === active.value)?.label ?? "");

const wide = useWide();
const { picked, pickedOrFirst, pick } = useSelection(() =>
  active.value === "todo" && todo.value ? itemsOf(todo.value) : [],
);
</script>

<template>
  <div class="h-full" @click="session.tapped($event)">
    <kit-sheet :opened="!wide && picked !== undefined" :title="picked?.title ?? ''" @close="pick()">
      <template #page>
        <kit-split :label="label" detail-label="Selected item">
          <template #list>
            <kit-screen :key="active" :title="label">
              <live-pause v-if="pause" :pause="pause" :data-from="dataFrom" />
              <sign-out v-if="active === 'safety'" :session="session" />
              <template v-else-if="active === 'todo'">
                <todo-list
                  v-if="todo"
                  :list="todo"
                  :selected="wide ? pickedOrFirst?.id : undefined"
                  :paused="pause !== undefined"
                  @pick="pick"
                />
              </template>
              <kit-empty v-else title="This screen is not here yet" />
            </kit-screen>
          </template>
          <template #tabs>
            <kit-tabs :tabs="tabs" :active="active" @pick="active = $event" />
          </template>
          <template #detail>
            <kit-detail
              v-if="active === 'todo' && todo"
              :title="pickedOrFirst?.title ?? emptyTitle(todo) ?? 'Select an item'"
            >
              <todo-detail :list="todo" :item="pickedOrFirst" />
            </kit-detail>
          </template>
        </kit-split>
      </template>
      <live-pause v-if="pause && picked" :pause="pause" :data-from="dataFrom" />
      <todo-detail v-if="todo && picked" :list="todo" :item="picked" />
    </kit-sheet>
  </div>
</template>
