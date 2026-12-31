<script setup lang="ts">
import { showAddress, type TabName, tabHere } from "#app/address.ts";
import AgentsDetail from "#app/agents/AgentsDetail.vue";
import AgentsList from "#app/agents/AgentsList.vue";
import AiIcon from "#app/agents/AiIcon.vue";
import {
  aiText,
  bandOf as agentBandOf,
  emptyTitle as agentsEmptyTitle,
  roleText,
  rowsOf as agentRowsOf,
} from "#app/agents/words.ts";
import type { IconName } from "#app/kit/icons.ts";
import KitDetail from "#app/kit/KitDetail.vue";
import KitPush from "#app/kit/KitPush.vue";
import KitScreen from "#app/kit/KitScreen.vue";
import KitSheet from "#app/kit/KitSheet.vue";
import KitSplit from "#app/kit/KitSplit.vue";
import KitTabs from "#app/kit/KitTabs.vue";
import { useSelection } from "#app/kit/useSelection.ts";
import { useWide } from "#app/kit/useWide.ts";
import type { Live } from "#app/live/Live.ts";
import LivePause from "#app/live/LivePause.vue";
import MachineDetail from "#app/machine/MachineDetail.vue";
import MachineList from "#app/machine/MachineList.vue";
import { emptyTitle as machineEmptyTitle, itemsOf as machineItemsOf } from "#app/machine/words.ts";
import MoreList from "#app/more/MoreList.vue";
import { moreHasProblem } from "#app/more/words.ts";
import PrsDetail from "#app/prs/PrsDetail.vue";
import PrsList from "#app/prs/PrsList.vue";
import { emptyTitle as prsEmptyTitle, refOf as prRefOf } from "#app/prs/words.ts";
import SafetyDetail from "#app/safety/SafetyDetail.vue";
import SafetyList from "#app/safety/SafetyList.vue";
import { useSafety } from "#app/safety/useSafety.ts";
import { detailTitle as safetyDetailTitle, itemsOf as safetyItemsOf } from "#app/safety/words.ts";
import type { Session } from "#app/session/Session.ts";
import TodoDetail from "#app/todo/TodoDetail.vue";
import TodoList from "#app/todo/TodoList.vue";
import { emptyTitle as todoEmptyTitle, itemsOf, openCount } from "#app/todo/words.ts";
import { computed, ref, watch } from "vue";

type View = TabName | "more";
type NarrowTab = "todo" | "agents" | "prs" | "more";

const { session, live } = defineProps<{ session: Session; live: Live }>();
const { todo, agents, prs, machine } = live.data;

const ALL_TABS = [
  { name: "todo", label: "To do", icon: "todo" },
  { name: "agents", label: "Agents", icon: "agents" },
  { name: "prs", label: "PRs", icon: "prs" },
  { name: "machine", label: "Machine", icon: "machine" },
  { name: "safety", label: "Safety", icon: "safety" },
] as const satisfies { name: TabName; label: string; icon: IconName }[];

const NARROW_TABS = [
  { name: "todo", label: "To do", icon: "todo" },
  { name: "agents", label: "Agents", icon: "agents" },
  { name: "prs", label: "PRs", icon: "prs" },
  { name: "more", label: "More", icon: "more" },
] as const satisfies { name: NarrowTab; label: string; icon: IconName }[];

const LABELS: Record<View, string> = {
  todo: "To do",
  agents: "Agents",
  prs: "PRs",
  machine: "Machine",
  safety: "Safety",
  more: "More",
};

const active = ref<View>(tabHere());
const wide = useWide();
const safety = useSafety(session);

const todoCount = computed(() =>
  todo.value && !live.pauses.todo.value ? openCount(todo.value) : 0,
);
const moreAlert = computed(() =>
  moreHasProblem(machine.value, live.pauses.machine.value !== undefined, safety.state.value),
);
const tabs = computed(() => {
  const source = wide.value ? ALL_TABS : NARROW_TABS;

  return source.map(({ name, label: text, icon }) => ({
    name,
    label: text,
    icon,
    count: name === "todo" ? todoCount.value : 0,
    alert: name === "more" ? moreAlert.value : false,
  }));
});
const activeTab = computed<View>(() => {
  if (!wide.value && (active.value === "machine" || active.value === "safety")) {
    return "more";
  }

  return active.value;
});
const pause = computed(() => {
  switch (active.value) {
    case "safety": {
      return safety.pause.value;
    }
    case "more": {
      return live.pauses.machine.value;
    }
    default: {
      return live.pauses[active.value].value;
    }
  }
});
const safetyFrom = computed(() =>
  safety.state.value.kind === "Loaded" ? safety.state.value.data.captured_utc : undefined,
);
const dataFrom = computed(() => {
  switch (active.value) {
    case "safety": {
      return safetyFrom.value;
    }
    case "more": {
      return machine.value?.captured_utc;
    }
    default: {
      return live.data[active.value].value?.captured_utc;
    }
  }
});
const label = computed(() => LABELS[active.value]);
const backLabel = computed(() =>
  !wide.value && (active.value === "machine" || active.value === "safety") ? "More" : undefined,
);

function openView(next: View) {
  if (next !== "more") {
    showAddress(next);
  }

  if (next === "safety") {
    void safety.load();
  } else {
    safety.stop();
  }
}

watch(active, openView, { immediate: true });
watch(wide, (isWide) => {
  if (isWide && active.value === "more") {
    active.value = "machine";
  }
});

const todoPick = useSelection(() =>
  active.value === "todo" && todo.value ? itemsOf(todo.value) : [],
);
const agentPick = useSelection(() =>
  active.value === "agents" && agents.value ? agentRowsOf(agents.value) : [],
);
const prPick = useSelection(() => (active.value === "prs" && prs.value ? prs.value.items : []));
const machinePick = useSelection(() =>
  active.value === "machine" && machine.value ? machineItemsOf(machine.value) : [],
);
const safetyPick = useSelection(() =>
  active.value === "safety" ? safetyItemsOf(safety.state.value) : [],
);

const sheetTitle = computed(() => {
  const titles: Partial<Record<View, string | undefined>> = {
    todo: todoPick.picked.value?.title,
    machine: machinePick.picked.value?.title,
    safety: safetyPick.picked.value?.title,
  };

  return titles[active.value];
});

const pushedAgent = computed(() =>
  !wide.value && active.value === "agents" ? agentPick.picked.value : undefined,
);
const pushedPr = computed(() =>
  !wide.value && active.value === "prs" ? prPick.picked.value : undefined,
);
const pushOpened = computed(() => pushedAgent.value !== undefined || pushedPr.value !== undefined);
const pushBack = computed(() => (pushedAgent.value ? "Agents" : "PRs"));
const pushTitle = computed(() => {
  if (pushedAgent.value) {
    return pushedAgent.value.name;
  }

  return pushedPr.value ? prRefOf(pushedPr.value) : "";
});
const pushSubtitle = computed(() => (pushedAgent.value ? roleText(pushedAgent.value) : undefined));
const pushBand = computed(() => (pushedAgent.value ? agentBandOf(pushedAgent.value) : undefined));

function closeDetail() {
  todoPick.pick();
  agentPick.pick();
  prPick.pick();
  machinePick.pick();
  safetyPick.pick();
}

function pickTab(next: View) {
  closeDetail();
  active.value = next;
}
</script>

<template>
  <div class="h-full" @click.capture="session.tapped($event)">
    <kit-sheet
      :opened="!wide && sheetTitle !== undefined"
      :title="sheetTitle ?? ''"
      @close="closeDetail"
    >
      <template #page>
        <kit-split :label="label" detail-label="Selected item" :pushed="pushOpened">
          <template #list>
            <kit-screen
              :key="active"
              :title="label"
              :back-label="backLabel"
              @back="pickTab('more')"
            >
              <live-pause v-if="pause" :pause="pause" :data-from="dataFrom" />
              <more-list
                v-if="active === 'more'"
                :machine="machine"
                :machine-paused="live.pauses.machine.value !== undefined"
                :safety="safety.state.value"
                @pick="pickTab"
              />
              <safety-list
                v-else-if="active === 'safety'"
                :state="safety.state.value"
                :session="session"
                :selected="wide ? safetyPick.picked.value?.id : undefined"
                :paused="pause !== undefined"
                @pick="safetyPick.pick"
                @reload="safety.load()"
              />
              <template v-else-if="active === 'todo'">
                <todo-list
                  v-if="todo"
                  :list="todo"
                  :selected="wide ? todoPick.pickedOrFirst.value?.id : undefined"
                  :paused="pause !== undefined"
                  @pick="todoPick.pick"
                />
              </template>
              <template v-else-if="active === 'agents'">
                <agents-list
                  v-if="agents"
                  :list="agents"
                  :selected="wide ? agentPick.pickedOrFirst.value?.id : undefined"
                  :paused="pause !== undefined"
                  @pick="agentPick.pick"
                />
              </template>
              <template v-else-if="active === 'prs'">
                <prs-list
                  v-if="prs"
                  :list="prs"
                  :selected="wide ? prPick.pickedOrFirst.value?.id : undefined"
                  :paused="pause !== undefined"
                  @pick="prPick.pick"
                />
              </template>
              <template v-else>
                <machine-list
                  v-if="machine"
                  :list="machine"
                  :selected="wide ? machinePick.pickedOrFirst.value?.id : undefined"
                  :paused="pause !== undefined"
                  @pick="machinePick.pick"
                />
              </template>
            </kit-screen>
          </template>
          <template #push>
            <kit-push
              v-if="!wide"
              :opened="pushOpened"
              :back-label="pushBack"
              :title="pushTitle"
              :subtitle="pushSubtitle"
              :band="pushBand"
              @close="closeDetail"
            >
              <template v-if="pushedAgent" #sub>
                <ai-icon :family="pushedAgent.family" />
                <span class="truncate">{{ aiText(pushedAgent) }}</span>
              </template>
              <live-pause v-if="pause && pushOpened" :pause="pause" :data-from="dataFrom" />
              <agents-detail
                v-if="pushedAgent && agents"
                :list="agents"
                :item="pushedAgent"
                :paused="pause !== undefined"
                in-push
              />
              <prs-detail
                v-else-if="pushedPr && prs"
                :list="prs"
                :item="pushedPr"
                :paused="pause !== undefined"
                in-push
              />
            </kit-push>
          </template>
          <template #tabs>
            <kit-tabs :tabs="tabs" :active="activeTab" @pick="pickTab" />
          </template>
          <template #detail>
            <kit-detail
              v-if="active === 'todo' && todo"
              :title="
                todoPick.pickedOrFirst.value?.title ??
                todoEmptyTitle(todo, pause !== undefined) ??
                'Select an item'
              "
            >
              <todo-detail
                :list="todo"
                :item="todoPick.pickedOrFirst.value"
                :paused="pause !== undefined"
              />
            </kit-detail>
            <kit-detail
              v-else-if="active === 'agents' && agents"
              :title="
                agentPick.pickedOrFirst.value?.name ??
                agentsEmptyTitle(agents, pause !== undefined) ??
                'Select an agent'
              "
            >
              <agents-detail
                :list="agents"
                :item="agentPick.pickedOrFirst.value"
                :paused="pause !== undefined"
              />
            </kit-detail>
            <kit-detail
              v-else-if="active === 'prs' && prs"
              :title="
                prPick.pickedOrFirst.value?.title ??
                prsEmptyTitle(prs, pause !== undefined) ??
                'Select a pull request'
              "
            >
              <prs-detail
                :list="prs"
                :item="prPick.pickedOrFirst.value"
                :paused="pause !== undefined"
              />
            </kit-detail>
            <kit-detail
              v-else-if="active === 'machine' && machine"
              :title="machinePick.pickedOrFirst.value?.title ?? machineEmptyTitle(machine) ?? ''"
            >
              <machine-detail
                :list="machine"
                :item="machinePick.pickedOrFirst.value"
                :paused="pause !== undefined"
              />
            </kit-detail>
            <kit-detail
              v-else-if="active === 'safety'"
              :title="safetyDetailTitle(safety.state.value, safetyPick.picked.value)"
            >
              <safety-detail :state="safety.state.value" :item="safetyPick.picked.value" />
            </kit-detail>
          </template>
        </kit-split>
      </template>
      <live-pause v-if="pause && sheetTitle !== undefined" :pause="pause" :data-from="dataFrom" />
      <todo-detail
        v-if="active === 'todo' && todo && todoPick.picked.value"
        :list="todo"
        :item="todoPick.picked.value"
        :paused="pause !== undefined"
      />
      <machine-detail
        v-else-if="active === 'machine' && machine && machinePick.picked.value"
        :list="machine"
        :item="machinePick.picked.value"
        :paused="pause !== undefined"
      />
      <safety-detail
        v-else-if="active === 'safety' && safetyPick.picked.value"
        :state="safety.state.value"
        :item="safetyPick.picked.value"
      />
    </kit-sheet>
  </div>
</template>
