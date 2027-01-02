<script setup lang="ts">
import ChatAdd from "#app/chat/ChatAdd.vue";
import ChatStrip from "#app/chat/ChatStrip.vue";
import type { Item } from "#app/chat/upload.ts";
import ChatField from "#app/chat/ChatField.vue";
import { CANNOT_SEND, type Outbox } from "#app/chat/outbox.ts";
import { useKeyboard } from "#app/chat/useKeyboard.ts";
import KitIcon from "#app/kit/KitIcon.vue";
import { computed, useId, useTemplateRef, watch } from "vue";

/** The message box of one agent. */
const { outbox, seat, name, after, gone, unreachable } = defineProps<{
  outbox: Outbox;
  seat: string;
  name: string;
  /** The last item of the conversation. */
  after?: string;
  /** Words can wait in the field, but nobody can get them. */
  gone?: boolean;
  /** The Mac cannot bring messages to this agent. */
  unreachable?: boolean;
}>();
const emit = defineEmits<{ sent: [] }>();

const { uploads } = outbox;
const items = computed(() => outbox.kept.value.drafts[seat]?.files ?? []);
const canSend = computed(
  () =>
    !gone &&
    !unreachable &&
    (text.value.trim() !== "" || items.value.length > 0) &&
    items.value.every((item) => item.ready),
);
const again = useTemplateRef("again");
let replacing: Item | undefined;
function pick(files: FileList, replace?: Item) {
  if (unreachable) {
    return;
  }
  const issue = uploads.pick(seat, files, replace);
  if (issue) {
    outbox.notices.value[seat] = issue;
  } else {
    delete outbox.notices.value[seat];
  }
}
function retry(item: Item) {
  if (!item.pick) {
    uploads.retry(item);
    return;
  }
  replacing = item;
  again.value?.click();
}
function picked() {
  const input = again.value;
  if (input?.files?.length) {
    pick(input.files, replacing);
  }
  if (input) {
    input.value = "";
  }
}
function drop(event: DragEvent) {
  if (
    Array.from(event.dataTransfer?.items ?? []).some(
      (item) => item.webkitGetAsEntry?.()?.isDirectory,
    )
  ) {
    event.preventDefault();
    outbox.notices.value[seat] = "Choose files inside the folder";
    return;
  }
  if (event.dataTransfer?.files.length) {
    event.preventDefault();
    pick(event.dataTransfer.files);
  }
}
const noticeId = useId();
const text = computed({
  get: () => outbox.draftOf(seat),
  set: (words) => outbox.write(seat, words),
});
const notice = computed(() => {
  if (unreachable) {
    return CANNOT_SEND;
  }

  return (
    outbox.notices.value[seat] ??
    (outbox.isFull.value ? "This device cannot store your words · A reload loses them" : undefined)
  );
});
const { fit } = useKeyboard();
// WebKit reports no blur for a field that leaves the page.
watch(() => unreachable, fit, { flush: "post" });

async function send() {
  if (canSend.value && (await outbox.send(seat, after))) {
    emit("sent");
  }
}
</script>

<template>
  <form
    class="chat-say"
    :class="{ 'chat-say-off': unreachable, 'chat-with-files': uploads.available.value }"
    @submit.prevent="send"
    @dragover.prevent
    @drop="drop"
  >
    <p
      :id="noticeId"
      class="chat-say-notice"
      :class="{ 'chat-say-calm': notice === CANNOT_SEND }"
      role="status"
    >
      {{ notice }}
    </p>
    <template v-if="!unreachable">
      <input ref="again" type="file" hidden @change="picked" />
      <chat-strip
        v-if="items.length"
        :items="items"
        :uploads="uploads"
        @remove="uploads.remove($event)"
        @retry="retry"
      />
    </template>
    <div class="chat-say-box kit-glass">
      <template v-if="uploads.available.value">
        <span v-if="unreachable" class="size-[44px] flex-none" />
        <chat-add v-else :class="{ invisible: gone }" @pick="pick" />
      </template>
      <chat-field
        v-model="text"
        :label="`Message to ${name}`"
        :described-by="noticeId"
        :away="unreachable"
        @pick="pick"
        @send="send"
        @left="fit"
      />
      <span v-if="unreachable" class="chat-say-send" />
      <button
        v-else
        type="submit"
        class="chat-say-send"
        aria-label="Send"
        :disabled="!canSend"
        @pointerdown.prevent
      >
        <kit-icon name="up" />
      </button>
    </div>
  </form>
</template>
