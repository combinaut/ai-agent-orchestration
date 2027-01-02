<script setup lang="ts">
import { type Block, blocksOf } from "#app/chat/blocks.ts";
import ChatEvents from "#app/chat/ChatEvents.vue";
import ChatInline from "#app/chat/ChatInline.vue";
import ChatNow from "#app/chat/ChatNow.vue";
import ChatProse from "#app/chat/ChatProse.vue";
import ChatSay from "#app/chat/ChatSay.vue";
import ChatSent from "#app/chat/ChatSent.vue";
import ChatSteps from "#app/chat/ChatSteps.vue";
import { usePlace } from "#app/chat/usePlace.ts";
import KitIcon from "#app/kit/KitIcon.vue";
import type { Message } from "#app/chat/draft.ts";
import type { Chat } from "#app/live/Chat.ts";
import LivePause from "#app/live/LivePause.vue";
import LiveState from "#app/live/LiveState.vue";
import { needsNotice, type Pause } from "#app/live/pause.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import type { ChatKind } from "#app/types/ChatKind.ts";
import { computed, provide, onBeforeUnmount, ref, useTemplateRef, watch } from "vue";

/** The conversation of one agent. */
const { chat, row, opened, gone, pause } = defineProps<{
  chat: Chat;
  row: AgentRow;
  /** False while the page slides out. */
  opened: boolean;
  /** Why the agent is no longer in the list. */
  gone?: string;
  pause?: Pause;
  dataFrom?: number;
}>();

const LABELS: Partial<Record<ChatKind, string>> = {
  Unknown: "Message",
  Question: "Question",
  Handover: "Handover",
};
const BEHIND = {
  steps: "Newer steps are not shown here.",
  session: "A new session took over.",
};
const TOPS = {
  idle: "Loading…",
  loading: "Loading…",
  full: "Earlier steps do not fit here.",
  failed: "",
};

const root = useTemplateRef<HTMLElement>("root");
/** Each step of an open run. */
const openSteps = ref(new Set<string>());
const talk = computed(() => chat.talk.value);
const blocks = computed(() => blocksOf(talk.value?.items ?? []));
const isOld = computed(() => gone !== undefined || chat.isOld.value);
const hasFailed = computed(() => chat.earlier.value === "failed" && gone === undefined);
/** What stands above the first item. It keeps its height while the words are old. */
const top = computed(() => {
  const { before, behind, items = [] } = talk.value ?? {};

  if (items.length === 0 || gone !== undefined || behind === "session") {
    return undefined;
  }

  if (before === null) {
    return "The conversation starts here.";
  }

  return isOld.value ? "" : TOPS[chat.earlier.value];
});
const isOpen = ({ steps }: Block) => steps?.some(({ id }) => openSteps.value.has(id)) ?? false;
const { isFollowing, holdForFold, goToNow } = usePlace({
  chat,
  root,
  headOf: (id) => blocks.value.find(({ steps }) => steps?.some((step) => step.id === id))?.id,
});

function fold(block: Block) {
  const wasOpen = isOpen(block);
  holdForFold();

  for (const { id } of block.steps ?? []) {
    if (wasOpen) {
      openSteps.value.delete(id);
    } else {
      openSteps.value.add(id);
    }
  }
}

/** An open run takes in the steps that join it. */
function keepOpen() {
  if (openSteps.value.size > 0) {
    const steps = blocks.value.filter(isOpen).flatMap((block) => block.steps ?? []);
    openSteps.value = new Set(steps.map(({ id }) => id));
  }
}

function follow() {
  if (opened) {
    chat.watch(row.id, row.seat);
  } else {
    chat.close();
  }
}

provide("chat", chat);
const { outbox } = chat;
const said = computed(() => outbox.kept.value.messages.filter(({ seat }) => seat === row.seat));
const last = computed(() => talk.value?.items.at(-1)?.id);
const wakes = computed(
  () => new Map(said.value.filter((m) => m.files?.length).map((m) => ["orch inbox " + m.id, m])),
);
const isWake = (block: Block) =>
  block.item.kind === "Owner" && wakes.value.has(block.item.text.trim());
function anchor(message: Message) {
  const { after, state } = message;
  const block = blocks.value.find(
    ({ id, steps }) => id === after || steps?.some((step) => step.id === after),
  );
  const wake = blocks.value.find(
    (b) => isWake(b) && wakes.value.get(b.item.text.trim()) === message,
  );
  return (wake || block)?.id ?? (state === "read" && !message.files?.length ? undefined : "");
}
const saidBelow = computed(() => {
  const below = new Map<string, Message[]>();

  for (const message of said.value) {
    const key = anchor(message);
    if (key !== undefined) {
      below.set(key, [...(below.get(key) ?? []), message]);
    }
  }

  return below;
});

watch(
  [() => row.seat, () => opened && gone === undefined, () => chat.isLive.value],
  ([seat, here, live]) => {
    if (here && live) {
      outbox.resume(seat);
    } else {
      outbox.pause(here ? seat : undefined);
    }
  },
  { immediate: true },
);
onBeforeUnmount(() => outbox.pause());
watch(blocks, keepOpen);
watch([() => row.id, () => row.seat, () => opened, () => gone], follow, { immediate: true });
onBeforeUnmount(() => chat.rest());
</script>

<template>
  <section
    ref="root"
    class="chat"
    :class="{ 'kit-stale': pause || isOld }"
    :aria-label="`Conversation of ${row.name}`"
  >
    <button v-if="hasFailed" type="button" class="chat-earlier" @click="chat.retryEarlier()">
      Could not load. Try again
    </button>
    <p v-else-if="top !== undefined" class="chat-top">{{ top }}</p>
    <template v-for="block in blocks" :key="block.id">
      <template v-if="isWake(block)" />
      <chat-events
        v-else-if="block.steps && block.run === 'events'"
        :events="block.steps"
        :open="isOpen(block)"
        @fold="fold(block)"
      />
      <chat-steps
        v-else-if="block.steps"
        :steps="block.steps"
        :open="isOpen(block)"
        @fold="fold(block)"
      />
      <div
        v-else-if="block.item.kind === 'Owner'"
        class="chat-mine chat-text"
        :data-item="block.id"
      >
        <span class="sr-only">You:</span>
        <chat-inline :text="block.item.text" />
      </div>
      <p
        v-else-if="block.item.kind === 'Gap' || block.item.kind === 'Handover'"
        class="chat-between"
        :data-item="block.id"
      >
        <strong v-if="LABELS[block.item.kind]">{{ LABELS[block.item.kind] }}</strong>
        <span><chat-inline :text="block.item.text" /></span>
      </p>
      <div v-else :class="`chat-${block.item.kind.toLowerCase()}`" :data-item="block.id">
        <p v-if="LABELS[block.item.kind]" class="chat-label">{{ LABELS[block.item.kind] }}</p>
        <span v-else class="sr-only">{{ row.name }}:</span>
        <chat-prose :text="block.item.text" />
      </div>
      <chat-sent
        v-for="message in saidBelow.get(block.id)"
        :key="message.id"
        :message="message"
        @again="outbox.sendAgain(message.id)"
      />
    </template>
    <chat-sent
      v-for="message in saidBelow.get('')"
      :key="message.id"
      :message="message"
      @again="outbox.sendAgain(message.id)"
    />
    <p v-if="talk?.behind" class="chat-between" role="status">
      <strong>{{ BEHIND[talk.behind] }}</strong>
      <span>Jump to now to see what came after.</span>
    </p>
    <live-state class="chat-state" :pause="pause" :data-from="dataFrom" />
    <live-pause v-if="pause && needsNotice(pause)" :pause="pause" :data-from="dataFrom" />
    <chat-now v-else :chat="chat" :row="row" :gone="gone" :pause="pause" />
    <div class="chat-foot">
      <div class="chat-jump">
        <span v-if="!isFollowing && isOld && !pause" class="chat-old">Not live</span>
        <button
          v-if="!isFollowing"
          type="button"
          class="kit-glass"
          aria-label="Jump to now"
          @click="goToNow"
        >
          <kit-icon name="down" />
        </button>
      </div>
      <chat-say
        :outbox="outbox"
        :seat="row.seat"
        :name="row.name"
        :after="last"
        :gone="gone !== undefined"
        @sent="goToNow"
      />
    </div>
  </section>
</template>
