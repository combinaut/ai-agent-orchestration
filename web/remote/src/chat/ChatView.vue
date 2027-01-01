<script setup lang="ts">
import { type Block, blocksOf } from "#app/chat/blocks.ts";
import ChatInline from "#app/chat/ChatInline.vue";
import ChatNow from "#app/chat/ChatNow.vue";
import ChatProse from "#app/chat/ChatProse.vue";
import ChatSteps from "#app/chat/ChatSteps.vue";
import { usePlace } from "#app/chat/usePlace.ts";
import KitIcon from "#app/kit/KitIcon.vue";
import type { Chat } from "#app/live/Chat.ts";
import LivePause from "#app/live/LivePause.vue";
import { needsNotice, type Pause } from "#app/live/pause.ts";
import type { AgentRow } from "#app/types/AgentRow.ts";
import type { ChatKind } from "#app/types/ChatKind.ts";
import { computed, onBeforeUnmount, ref, useTemplateRef, watch } from "vue";

/** The conversation of one agent, to watch only. */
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
  Unknown: "Unknown sender",
  Question: "Question",
  Gap: "Gap",
  Handover: "Handover",
};
const BEHIND = {
  steps: "Newer steps are not shown here.",
  session: "A new session took over.",
};
const EARLIER = {
  idle: "Load earlier",
  loading: "Loading earlier…",
  failed: "Could not load. Try again",
};

const root = useTemplateRef<HTMLElement>("root");
/** Each step that was in a run when it was opened. */
const openSteps = ref(new Set<string>());
const talk = computed(() => chat.talk.value);
const blocks = computed(() => blocksOf(talk.value?.items ?? []));
const isOld = computed(() => gone !== undefined || chat.isOld.value);
const isOpen = ({ steps }: Block) => steps?.some(({ id }) => openSteps.value.has(id)) ?? false;
const { isFollowing, holdForFold, goToNow } = usePlace({
  chat,
  root,
  headOf: (id) => blocks.value.find(({ steps }) => steps?.some((step) => step.id === id))?.id,
});

function fold(block: Block) {
  const wasOpen = isOpen(block);
  const kept = talk.value?.items.filter(({ id }) => openSteps.value.has(id)) ?? [];
  openSteps.value = new Set(kept.map(({ id }) => id));
  holdForFold();

  for (const { id } of block.steps ?? []) {
    if (wasOpen) {
      openSteps.value.delete(id);
    } else {
      openSteps.value.add(id);
    }
  }
}

function follow() {
  if (opened && !gone) {
    chat.watch(row.id);
    return;
  }

  chat.rest();

  if (!opened) {
    chat.place = { isFollowing: true };
  }
}

watch(() => [row.id, opened, gone], follow, { immediate: true });
onBeforeUnmount(() => chat.rest());
</script>

<template>
  <section
    ref="root"
    class="chat"
    :class="{ 'kit-stale': pause || isOld }"
    :aria-label="`Conversation of ${row.name}`"
  >
    <button
      v-if="talk?.before && !gone"
      type="button"
      class="chat-earlier"
      :aria-disabled="chat.earlier.value === 'loading'"
      @click="chat.loadEarlier()"
    >
      {{ EARLIER[chat.earlier.value] }}
    </button>
    <template v-for="block in blocks" :key="block.id">
      <chat-steps
        v-if="block.steps"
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
        <strong>{{ LABELS[block.item.kind] }}</strong>
        <span><chat-inline :text="block.item.text" /></span>
      </p>
      <div v-else :class="`chat-${block.item.kind.toLowerCase()}`" :data-item="block.id">
        <p v-if="LABELS[block.item.kind]" class="chat-label">{{ LABELS[block.item.kind] }}</p>
        <span v-else class="sr-only">{{ row.name }}:</span>
        <chat-prose :text="block.item.text" />
      </div>
    </template>
    <p v-if="talk && blocks.length === 0" class="chat-between">No messages yet.</p>
    <p v-if="talk?.behind" class="chat-between" role="status">
      <strong>{{ BEHIND[talk.behind] }}</strong>
      <span>Jump to now to see what came after.</span>
    </p>
    <live-pause v-if="pause && needsNotice(pause)" :pause="pause" :data-from="dataFrom" />
    <chat-now v-else :chat="chat" :row="row" :gone="gone" :pause="pause" />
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
  </section>
</template>
