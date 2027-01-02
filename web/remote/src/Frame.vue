<script setup lang="ts">
import { showAddress, type TabName, tabHere } from "#app/address.ts";
import AgentsDetail from "#app/agents/AgentsDetail.vue";
import AgentsList from "#app/agents/AgentsList.vue";
import AiIcon from "#app/agents/AiIcon.vue";
import {
  agentInSeat,
  agentNamed,
  barText,
  emptyTitle as agentsEmptyTitle,
  roleText,
  rowsOf as agentRowsOf,
} from "#app/agents/words.ts";
import ChatView from "#app/chat/ChatView.vue";
import type { IconName } from "#app/kit/icons.ts";
import KitDetail from "#app/kit/KitDetail.vue";
import KitIcon from "#app/kit/KitIcon.vue";
import KitPush from "#app/kit/KitPush.vue";
import KitScreen from "#app/kit/KitScreen.vue";
import KitShape from "#app/kit/KitShape.vue";
import KitSheet from "#app/kit/KitSheet.vue";
import KitSplit from "#app/kit/KitSplit.vue";
import KitTabs from "#app/kit/KitTabs.vue";
import type { Places } from "#app/kit/places.ts";
import { isStale as isAgentsStale } from "#app/kit/source.ts";
import { useLeaving } from "#app/kit/useLeaving.ts";
import { useSelection } from "#app/kit/useSelection.ts";
import { useTurn } from "#app/kit/useTurn.ts";
import { useWide } from "#app/kit/useWide.ts";
import type { Live } from "#app/live/Live.ts";
import LivePause from "#app/live/LivePause.vue";
import LiveState from "#app/live/LiveState.vue";
import { needsNotice } from "#app/live/pause.ts";
import MachineDetail from "#app/machine/MachineDetail.vue";
import MachineList from "#app/machine/MachineList.vue";
import { emptyTitle as machineEmptyTitle, itemsOf as machineItemsOf } from "#app/machine/words.ts";
import MoreList from "#app/more/MoreList.vue";
import { machineProblem, safetyProblem } from "#app/more/words.ts";
import PrsDetail from "#app/prs/PrsDetail.vue";
import PrsList from "#app/prs/PrsList.vue";
import PrsLink from "#app/prs/PrsLink.vue";
import { emptyTitle as prsEmptyTitle, orderedOf as prsOrderedOf } from "#app/prs/words.ts";
import SafetyDetail from "#app/safety/SafetyDetail.vue";
import SafetyList from "#app/safety/SafetyList.vue";
import { useSafety } from "#app/safety/useSafety.ts";
import { detailTitle as safetyDetailTitle, itemsOf as safetyItemsOf } from "#app/safety/words.ts";
import type { Session } from "#app/session/Session.ts";
import { bandFor, prFor } from "#app/todo/links.ts";
import TodoDetail from "#app/todo/TodoDetail.vue";
import TodoFrom from "#app/todo/TodoFrom.vue";
import TodoList from "#app/todo/TodoList.vue";
import {
  emptyTitle as todoEmptyTitle,
  isStale as isTodoStale,
  openCount,
  orderedOf,
  wholeText,
} from "#app/todo/words.ts";
import { computed, nextTick, ref, useTemplateRef, watch } from "vue";

type View = TabName | "more";
type NarrowTab = "todo" | "agents" | "prs" | "more";

const { session, live } = defineProps<{ session: Session; live: Live }>();
const { agents, prs, machine } = live.data;
const todo = live.todo.view;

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
useTurn();
const screen = useTemplateRef<InstanceType<typeof KitScreen>>("screen");
const push = useTemplateRef<InstanceType<typeof KitPush>>("push");
const places: Places = new Map();
/** The cards of Agents whose finished agents are shown. */
const openCards = ref(new Set<string>());
/** What More shows when its tab is picked again. */
let morePage: View = "more";
const safety = useSafety(session);

/** Both dots keep their last state while the stream is paused. */
const todoAlert = computed(() => todo.value && openCount(todo.value) > 0);
const moreAlert = computed(
  () => machineProblem(machine.value, false) || safetyProblem(safety.state.value, false),
);
function tabAlert(name: View) {
  if (name === "todo" && todoAlert.value) {
    return "has open items";
  }

  return name === "more" && moreAlert.value ? "needs attention" : "";
}

const tabs = computed(() => {
  const source = wide.value ? ALL_TABS : NARROW_TABS;

  return source.map(({ name, label: text, icon }) => ({
    name,
    label: text,
    icon,
    alert: tabAlert(name),
  }));
});
/** Machine and Safety open over More on a phone. */
const activeTab = computed<View>(() => {
  if (!wide.value && (active.value === "machine" || active.value === "safety")) {
    return "more";
  }

  return active.value;
});
const safetyFrom = computed(() =>
  safety.state.value.kind === "Loaded" ? safety.state.value.data.captured_utc : undefined,
);

/** True until the first snapshot, unless the page has stopped trying. */
const isLoading = (view: TabName) =>
  view !== "safety" && !live.data[view].value && !live.shown[view].value?.reload;

function pauseOf(view: View) {
  if (view === "safety") {
    return safety.pause.value;
  }

  return live.shown[view === "more" ? "machine" : view].value;
}

function dataFromOf(view: View) {
  if (view === "safety") {
    return safetyFrom.value;
  }

  return live.data[view === "more" ? "machine" : view].value?.captured_utc;
}

const pause = computed(() => pauseOf(active.value));
const dataFrom = computed(() => dataFromOf(active.value));
const listPause = computed(() => pauseOf(activeTab.value));
const listFrom = computed(() => dataFromOf(activeTab.value));
const label = computed(() => LABELS[activeTab.value]);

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

const todoPick = useSelection(() => (todo.value ? orderedOf(todo.value) : []));
const agentPick = useSelection(() => (agents.value ? agentRowsOf(agents.value) : []), {
  keepsGone: true,
});
watch(
  () => live.chat.row.value,
  (row) => row && agentPick.goOn(row),
  { flush: "sync" },
);
const prPick = useSelection(() => (prs.value ? prsOrderedOf(prs.value) : []));
const machinePick = useSelection(() => (machine.value ? machineItemsOf(machine.value) : []));
const safetyPick = useSelection(() => safetyItemsOf(safety.state.value));
/** On a phone these items open in a sheet, all others on a page. */
const sheetPicks = { todo: todoPick, machine: machinePick, safety: safetyPick };
const pagePicks = { agents: agentPick, prs: prPick };

type Picks = Partial<
  Record<View, Pick<ReturnType<typeof useSelection<{ id: string }>>, "picked" | "pick">>
>;

function pickedIn(picks: Picks) {
  return picks[active.value]?.picked.value;
}

function closeSheets(except?: View) {
  for (const [view, { pick }] of Object.entries(sheetPicks)) {
    if (view !== except) {
      pick();
    }
  }
}

watch(wide, (isWide) => {
  if (!isWide) {
    closeSheets(active.value);
  }
});

const shownTodo = useLeaving(() => todoPick.picked.value);
const shownMachine = useLeaving(() => machinePick.picked.value);
const shownSafety = useLeaving(() => safetyPick.picked.value);
const isFactsOpen = ref(false);
const shownFacts = useLeaving(() => (isFactsOpen.value ? agentPick.picked.value : undefined));
const sheetOpened = computed(
  () =>
    (isFactsOpen.value && agentPick.picked.value !== undefined) ||
    (!wide.value && pickedIn(sheetPicks) !== undefined),
);
const sheetTitle = computed(() => {
  const titles: Partial<Record<View, string | undefined>> = {
    todo: shownTodo.value && wholeText(shownTodo.value),
    agents: shownFacts.value?.name,
    machine: shownMachine.value?.title,
    safety: shownSafety.value?.title,
  };

  return titles[active.value] ?? "";
});

/** The To do item in the sheet, or beside the list. */
const openTodo = computed(() => (wide.value ? todoPick.pickedOrFirst.value : shownTodo.value));
const isReading = computed(() => active.value === "todo" && Boolean(openTodo.value?.text));
const openTodoBand = computed(() => openTodo.value && bandFor(openTodo.value, agents.value));
const openTodoPr = computed(
  () => openTodo.value && prFor(openTodo.value, prs.value, live.shown.prs.value !== undefined),
);
const todoStale = computed(
  () =>
    live.shown.todo.value !== undefined || (todo.value !== undefined && isTodoStale(todo.value)),
);

const pushOpened = computed(
  () => !wide.value && (active.value !== activeTab.value || pickedIn(pagePicks) !== undefined),
);
const leavingView = useLeaving(() => (active.value === activeTab.value ? undefined : active.value));
const pushedView = computed(() => (activeTab.value === "more" ? leavingView.value : undefined));
const leavingAgent = useLeaving(() => agentPick.picked.value);
const agentKey = useLeaving(() => agentPick.key.value);
const leavingPr = useLeaving(() => prPick.picked.value);
/** The pull request on the page, or beside the list. */
const openPr = computed(() => (wide.value ? prPick.pickedOrFirst.value : leavingPr.value));
const openPrAgent = computed(() => openPr.value && agentNamed(openPr.value.owner, agents.value));
const agentsStale = computed(
  () =>
    live.shown.agents.value !== undefined ||
    (agents.value !== undefined && isAgentsStale(agents.value)),
);
/** What the Mac says now counts, else the one agent in the seat. */
const hasSuccessor = computed(() => {
  const { isNow, row } = live.chat;

  if (isNow.value && row.value !== undefined) {
    return row.value !== null;
  }

  const seat = agentPick.picked.value?.seat;

  return Boolean(seat && agents.value && agentInSeat(seat, agents.value));
});
/** The open agent or its successor, by a list that the Mac can read. */
const knownAgent = computed(() => {
  const agent = agentPick.picked.value;

  if (!agent || !agents.value || isAgentsStale(agents.value)) {
    return undefined;
  }

  return agentPick.isGone.value ? agentInSeat(agent.seat, agents.value)?.id : agent.id;
});
watch(knownAgent, (known) => known && live.chat.recover());
const agentGone = computed(() => {
  if (!agentPick.isGone.value) {
    return undefined;
  }

  if (agents.value && isAgentsStale(agents.value)) {
    return "The Mac cannot see its agents now.";
  }

  return hasSuccessor.value ? undefined : "This agent is no longer in the list.";
});
const pushedAgent = computed(() => (active.value === "agents" ? leavingAgent.value : undefined));
const pushedPr = computed(() => (active.value === "prs" ? leavingPr.value : undefined));
const pushTitle = computed(() => {
  if (pushedView.value) {
    return LABELS[pushedView.value];
  }

  if (pushedAgent.value) {
    return pushedAgent.value.name;
  }

  return pushedPr.value ? `PR ${pushedPr.value.number}` : "";
});
const pushName = computed(
  () => `${active.value}/${(pushedAgent.value ? agentKey.value : pushedPr.value?.id) ?? ""}`,
);

/** Safari leaves the focus where it is when a button is tapped. A click by key has no detail. */
function tap(event: MouseEvent) {
  if (event.target instanceof Element) {
    const ring = event.detail === 0 ? undefined : { focusVisible: false };
    event.target.closest("button")?.focus({ preventScroll: true, ...ring });
  }
}

function closeDetail() {
  if (isFactsOpen.value) {
    isFactsOpen.value = false;
    return;
  }

  const picks: Picks = { ...sheetPicks, ...pagePicks };
  picks[active.value]?.pick();
}

function closePush() {
  closeDetail();
  active.value = activeTab.value;
}

/** Each tab keeps its open page; a sheet closes. */
async function changeTab(next: View) {
  isFactsOpen.value = false;

  if (!wide.value) {
    closeSheets();
  }

  if (activeTab.value === "more") {
    morePage = active.value;
  }

  active.value = next === "more" ? morePage : next;
  await nextTick();
  (pushOpened.value ? push.value : screen.value)?.comeIn();
}

function foldCard(card: string) {
  if (!openCards.value.delete(card)) {
    openCards.value.add(card);
  }
}

async function openAgent(id: string) {
  agentPick.pick(id);
  await changeTab("agents");
}

/** A tap on the open tab closes its page, or goes to the top of its list. */
async function pickTab(next: View) {
  if (next !== activeTab.value) {
    await changeTab(next);
  } else if (pushOpened.value) {
    closePush();
  } else {
    closeDetail();
    screen.value?.goToTop();
  }
}
</script>

<template>
  <div class="relative h-full overflow-clip" @click.capture="tap">
    <kit-sheet :opened="sheetOpened" :title="sheetTitle" :reading="isReading" @close="closeDetail">
      <template v-if="active === 'todo' && shownTodo" #above>
        <todo-from :item="shownTodo" :band="openTodoBand" :stale="todoStale" />
      </template>
      <template #page>
        <kit-split :label="label" detail-label="Selected item" :pushed="pushOpened">
          <template #list>
            <kit-screen
              :key="activeTab"
              ref="screen"
              :name="activeTab"
              :places="places"
              :title="label"
            >
              <template #state>
                <live-state :pause="listPause" :data-from="listFrom" />
              </template>
              <live-pause
                v-if="listPause && needsNotice(listPause)"
                :pause="listPause"
                :data-from="listFrom"
              />
              <more-list
                v-if="activeTab === 'more'"
                :machine="machine"
                :machine-paused="live.shown.machine.value !== undefined"
                :safety="safety.state.value"
                :safety-paused="safety.pause.value !== undefined"
                @pick="active = $event"
              />
              <safety-list
                v-else-if="activeTab === 'safety'"
                :state="safety.state.value"
                :session="session"
                :selected="wide ? safetyPick.picked.value?.id : undefined"
                :paused="pause !== undefined"
                @pick="safetyPick.pick"
                @reload="safety.load()"
              />
              <kit-shape
                v-else-if="isLoading(activeTab)"
                :kind="activeTab"
                :text="`Loading ${label}…`"
              />
              <template v-else-if="activeTab === 'todo'">
                <todo-list
                  v-if="todo"
                  :list="todo"
                  :todo="live.todo"
                  :agents="agents"
                  :prs="prs"
                  :selected="wide ? todoPick.pickedOrFirst.value?.id : undefined"
                  :paused="pause !== undefined"
                  @pick="todoPick.pick"
                  @agent="openAgent"
                />
              </template>
              <template v-else-if="activeTab === 'agents'">
                <agents-list
                  v-if="agents"
                  :list="agents"
                  :open="openCards"
                  :selected="wide ? agentPick.pickedOrFirst.value?.id : undefined"
                  :paused="pause !== undefined"
                  @pick="agentPick.pick"
                  @fold="foldCard"
                />
              </template>
              <template v-else-if="activeTab === 'prs'">
                <prs-list
                  v-if="prs"
                  :list="prs"
                  :agents="agents"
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
              :key="activeTab"
              ref="push"
              :name="pushName"
              :places="places"
              :own-place="pushedAgent !== undefined"
              :opened="pushOpened"
              :back-label="label"
              :title="pushTitle"
              @close="closePush"
            >
              <template v-if="pushedAgent" #sub>
                <ai-icon :family="pushedAgent.family" />
                <span class="chat-ai">{{ barText(pushedAgent) }}</span>
              </template>
              <template #state>
                <live-state v-if="pushTitle" :pause="pause" :data-from="dataFrom" />
                <button
                  v-if="pushedAgent"
                  type="button"
                  class="chat-more kit-glass"
                  aria-haspopup="dialog"
                  @click="isFactsOpen = true"
                >
                  <kit-icon name="more" />
                  <span class="sr-only">About this agent</span>
                </button>
              </template>
              <live-pause
                v-if="pause && pushTitle && !pushedAgent && needsNotice(pause)"
                :pause="pause"
                :data-from="dataFrom"
              />
              <machine-list
                v-if="pushedView === 'machine' && machine"
                :list="machine"
                :paused="pause !== undefined"
                @pick="machinePick.pick"
              />
              <kit-shape
                v-else-if="pushedView === 'machine' && isLoading('machine')"
                kind="machine"
                text="Loading Machine…"
              />
              <safety-list
                v-else-if="pushedView === 'safety'"
                :state="safety.state.value"
                :session="session"
                :paused="pause !== undefined"
                @pick="safetyPick.pick"
                @reload="safety.load()"
              />
              <chat-view
                v-else-if="pushedAgent"
                :key="agentKey"
                :chat="live.chat"
                :gone="agentGone"
                :row="pushedAgent"
                :opened="pushOpened"
                :pause="pause"
                :data-from="dataFrom"
              />
              <prs-detail
                v-else-if="pushedPr && prs"
                :list="prs"
                :item="pushedPr"
                :agent="openPrAgent"
                :agent-stale="agentsStale"
                :paused="pause !== undefined"
                in-push
                @agent="openAgent"
              />
              <template v-if="pushedPr" #dock>
                <prs-link :url="pushedPr.url" />
              </template>
            </kit-push>
          </template>
          <template #tabs>
            <kit-tabs :tabs="tabs" :active="activeTab" @pick="pickTab" />
          </template>
          <template #detail>
            <kit-detail
              v-if="active === 'todo' && todo"
              :title="
                (openTodo && wholeText(openTodo)) ??
                todoEmptyTitle(todo, pause !== undefined) ??
                'Select an item'
              "
              :reading="isReading"
            >
              <template v-if="openTodo" #above>
                <todo-from :item="openTodo" :band="openTodoBand" :stale="todoStale" />
              </template>
              <todo-detail
                :list="todo"
                :item="openTodo"
                :todo="live.todo"
                :agents="agents"
                :pr="openTodoPr"
                :paused="pause !== undefined"
                @agent="openAgent"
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
              <template v-if="agentPick.picked.value" #above>
                <p class="kit-soft text-[0.89rem] wrap-anywhere">
                  {{ roleText(agentPick.picked.value) }}
                </p>
              </template>
              <template v-if="agentPick.picked.value" #end>
                <button
                  type="button"
                  class="chat-more kit-glass"
                  aria-haspopup="dialog"
                  @click="isFactsOpen = true"
                >
                  <kit-icon name="more" />
                  <span class="sr-only">About this agent</span>
                </button>
              </template>
              <chat-view
                v-if="agentPick.picked.value"
                :key="agentKey"
                :chat="live.chat"
                :gone="agentGone"
                :row="agentPick.picked.value"
                opened
                :pause="pause"
                :data-from="dataFrom"
              />
              <agents-detail
                v-else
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
                :item="openPr"
                :agent="openPrAgent"
                :agent-stale="agentsStale"
                :paused="pause !== undefined"
                @agent="openAgent"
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
      <template #state>
        <live-state v-if="sheetTitle" :pause="pause" :data-from="dataFrom" />
      </template>
      <live-pause
        v-if="pause && sheetTitle && needsNotice(pause)"
        :pause="pause"
        :data-from="dataFrom"
      />
      <todo-detail
        v-if="active === 'todo' && todo && shownTodo"
        :key="String(sheetOpened)"
        :list="todo"
        :item="shownTodo"
        :todo="live.todo"
        :agents="agents"
        :pr="openTodoPr"
        :paused="pause !== undefined"
        @agent="openAgent"
      />
      <agents-detail
        v-else-if="active === 'agents' && agents && shownFacts"
        :list="agents"
        :item="shownFacts"
        :gone="agentGone"
        :paused="pause !== undefined"
      />
      <machine-detail
        v-else-if="active === 'machine' && machine && shownMachine"
        :list="machine"
        :item="shownMachine"
        :paused="pause !== undefined"
      />
      <safety-detail
        v-else-if="active === 'safety' && shownSafety"
        :state="safety.state.value"
        :item="shownSafety"
      />
    </kit-sheet>
  </div>
</template>
